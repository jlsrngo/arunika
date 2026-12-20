pub mod model;

use crate::components::{icon_pill_button, popup_header, primary_pill_button, secondary_pill_button};
use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    Anchor, App, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, PathPromptOptions, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use model::{
    AccountProfile, CliQuotaWindow, CliSourceItem, DEFAULT_MCP_TIMEOUT_MS,
    DEFAULT_PAIRING_TTL_SECS, MAX_PAIRING_ATTEMPTS, McpResourceItem, McpServerConfigItem,
    McpServerItem, McpToolItem, McpTransportKind, MessagingStatusInfo, OfficeAutomationPrefs,
    PairedDeviceItem, PairingChallengeItem, PosStatusInfo, ProviderItem, RemoteAccessStatusItem,
    SettingsTab, automation_prefs_patch, default_pairing_scopes, encode_mcp_path_segment,
    format_cli_model_label, format_command_line, format_expiry_date, format_key_value_lines,
    format_pairing_countdown, format_pairing_timestamp, format_resource_preview,
    is_free_model, mcp_remove_patch, mcp_status_label, mcp_toggle_patch, mcp_upsert_patch,
    merge_mcp_servers, model_family_tag, pairing_attempts_label, pairing_create_payload,
    pairing_revoke_path, pairing_scope_catalog, pairing_ttl_presets, parse_automation_prefs,
    parse_cli_quota_buckets, parse_cli_sources, parse_mcp_resources, parse_mcp_settings,
    parse_mcp_status, parse_pairing_challenge, parse_pairing_summary, parse_providers_list,
    parse_remote_access_status, provider_presets, remote_access_state_label, scope_label,
    validate_mcp_form, validate_mcp_server_name,
};
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub enum SettingsPageEvent {
    CloseRequested,
    ProviderUpdated,
}

impl gpui_kit::EventEmitter<SettingsPageEvent> for SettingsPage {}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SectionLoadState {
    Idle,
    Loading,
    Ready,
    Failed(SharedString),
}

pub struct SettingsPage {
    engine: EngineBridge,
    workspace_path: SharedString,
    active_tab: SettingsTab,
    loading: bool,
    status_banner: Option<(bool, SharedString)>,
    providers_state: SectionLoadState,
    cli_state: SectionLoadState,
    pos_state: SectionLoadState,
    messaging_state: SectionLoadState,
    account_state: SectionLoadState,

    providers: Vec<ProviderItem>,
    show_provider_form: bool,
    editing_provider_id: Option<String>,
    selected_preset: String,
    prov_name_input: Entity<InputState>,
    prov_url_input: Entity<InputState>,
    prov_key_input: Entity<InputState>,
    prov_model_input: Entity<InputState>,
    prov_model_search_input: Entity<InputState>,
    prov_free_only: bool,
    selected_models: Vec<String>,
    fetched_models: Vec<String>,
    provider_test_msg: Option<(bool, SharedString)>,
    prov_ping_busy: Option<String>,

    cli_sources: Vec<CliSourceItem>,
    cli_quotas: std::collections::HashMap<String, Vec<CliQuotaWindow>>,
    cli_selected_models: std::collections::HashMap<String, String>,
    cli_model_lists: std::collections::HashMap<String, Vec<String>>,
    cli_model_menus_open: std::collections::HashMap<String, bool>,
    cli_ping_busy: Option<String>,
    expanded_cli: std::collections::HashSet<String>,
    cli_busy: bool,

    pos_host_input: Entity<InputState>,
    pos_key_input: Entity<InputState>,
    pos_user_input: Entity<InputState>,
    pos_pass_input: Entity<InputState>,
    pos_guide_step: Option<usize>,
    tg_guide_step: Option<usize>,
    pos_status: PosStatusInfo,

    automation: OfficeAutomationPrefs,

    msg_enabled: bool,
    msg_token_input: Entity<InputState>,
    msg_user_input: Entity<InputState>,
    msg_folder_input: Entity<InputState>,
    msg_status: MessagingStatusInfo,

    mcp_state: SectionLoadState,
    mcp_configs: Vec<McpServerConfigItem>,
    mcp_servers: Vec<McpServerItem>,
    mcp_tools: Vec<McpToolItem>,
    mcp_resources: Vec<McpResourceItem>,
    mcp_auth: std::collections::HashMap<String, bool>,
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

    pairing_state: SectionLoadState,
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

    active_account: Option<AccountProfile>,
    stored_accounts: Vec<AccountProfile>,
    acc_name_input: Entity<InputState>,
    acc_email_input: Entity<InputState>,
    acc_plan_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsPage {
    pub fn new(
        engine: EngineBridge,
        initial_workspace: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let workspace_path: SharedString = initial_workspace.unwrap_or_default().into();

        let mut page = Self {
            engine,
            workspace_path,
            active_tab: SettingsTab::Models,
            loading: false,
            status_banner: None,
            providers_state: SectionLoadState::Idle,
            cli_state: SectionLoadState::Idle,
            pos_state: SectionLoadState::Idle,
            messaging_state: SectionLoadState::Idle,
            account_state: SectionLoadState::Idle,

            providers: Vec::new(),
            show_provider_form: false,
            editing_provider_id: None,
            selected_preset: "openai".to_string(),
            prov_name_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("e.g. OpenAI Production")),
            prov_url_input: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("https://api.openai.com/v1")
                    .default_value("https://api.openai.com/v1")
            }),
            prov_key_input: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("sk-...");
                st.set_masked(true, window, cx);
                st
            }),
            prov_model_input: cx.new(|cx| InputState::new(window, cx).placeholder("gpt-4o")),
            prov_model_search_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("Search models...")),
            prov_free_only: false,
            selected_models: Vec::new(),
            fetched_models: Vec::new(),
            provider_test_msg: None,
            prov_ping_busy: None,

            cli_sources: Vec::new(),
            cli_quotas: std::collections::HashMap::new(),
            cli_selected_models: std::collections::HashMap::new(),
            cli_model_lists: std::collections::HashMap::new(),
            cli_model_menus_open: std::collections::HashMap::new(),
            cli_ping_busy: None,
            expanded_cli: std::collections::HashSet::new(),
            cli_busy: false,

            pos_host_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("http://127.0.0.1:8080")),
            pos_key_input: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("API Key");
                st.set_masked(true, window, cx);
                st
            }),
            pos_user_input: cx.new(|cx| InputState::new(window, cx).placeholder("Operator username")),
            pos_pass_input: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("Operator password");
                st.set_masked(true, window, cx);
                st
            }),
            pos_guide_step: None,
            tg_guide_step: None,
            pos_status: PosStatusInfo::default(),

            automation: OfficeAutomationPrefs::default(),

            msg_enabled: false,
            msg_token_input: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("123456:ABC-DEF...");
                st.set_masked(true, window, cx);
                st
            }),
            msg_user_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("Telegram User ID")),
            msg_folder_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("Target workspace folder")),
            msg_status: MessagingStatusInfo::default(),

            mcp_state: SectionLoadState::Idle,
            mcp_configs: Vec::new(),
            mcp_servers: Vec::new(),
            mcp_tools: Vec::new(),
            mcp_resources: Vec::new(),
            mcp_auth: std::collections::HashMap::new(),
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

            pairing_state: SectionLoadState::Idle,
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

            active_account: None,
            stored_accounts: Vec::new(),
            acc_name_input: cx.new(|cx| InputState::new(window, cx).placeholder("Display Name")),
            acc_email_input: cx.new(|cx| InputState::new(window, cx).placeholder("you@company.com")),
            acc_plan_input: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Workstation Pro")
                    .default_value("Workstation Pro")
            }),
            _subscriptions: Vec::new(),
        };
        let search_sub = cx.subscribe(&page.prov_model_search_input, |_, _, event, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        });
        page._subscriptions.push(search_sub);
        page
    }

    pub fn set_workspace_path(&mut self, path: SharedString, cx: &mut Context<Self>) {
        let changed = self.workspace_path != path;
        self.workspace_path = path;
        if changed {
            self.mcp_state = SectionLoadState::Idle;
            if self.active_tab == SettingsTab::Mcp {
                self.load_mcp(cx);
            }
        }
        cx.notify();
    }

    pub fn refresh_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sync_started = std::time::Instant::now();
        let win = window.window_handle();
        let async_started = std::time::Instant::now();
        let timeout = std::time::Duration::from_secs(3);

        self.loading = true;
        self.providers_state = SectionLoadState::Loading;
        self.cli_state = SectionLoadState::Loading;
        self.pos_state = SectionLoadState::Loading;
        self.messaging_state = SectionLoadState::Loading;
        self.account_state = SectionLoadState::Loading;
        self.mcp_state = SectionLoadState::Idle;
        self.pairing_state = SectionLoadState::Idle;
        cx.notify();
        if self.active_tab == SettingsTab::Mcp {
            self.load_mcp(cx);
        }
        if self.active_tab == SettingsTab::Pairing {
            self.load_pairing(cx);
        }

        let remaining = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(5));
        let mark_done = move |rem: &std::sync::Arc<std::sync::atomic::AtomicUsize>| {
            if rem.fetch_sub(1, std::sync::atomic::Ordering::SeqCst) == 1 {
                crate::engine_api::perf::record_metric(
                    "ui.settings.refresh_all.async_total",
                    async_started.elapsed().as_secs_f64() * 1000.0,
                    None,
                );
            }
        };

        {
            let engine = self.engine.clone();
            let rem = remaining.clone();
            cx.spawn(async move |this, cx| {
                let prov_res = engine
                    .dispatch_json_timeout("GET", "/api/providers", Value::Null, timeout)
                    .await;
                let _ = this.update(cx, |page, cx| {
                    match prov_res {
                        Ok(v) => {
                            page.providers = parse_providers_list(&v);
                            page.providers_state = SectionLoadState::Ready;
                        }
                        Err(e) => {
                            page.providers_state = SectionLoadState::Failed(e.into());
                        }
                    }
                    page.loading = false;
                    cx.notify();
                });
                mark_done(&rem);
            })
            .detach();
        }

        {
            let engine = self.engine.clone();
            let rem = remaining.clone();
            cx.spawn(async move |this, cx| {
                let cli_res = engine
                    .dispatch_json_timeout(
                        "GET",
                        "/api/providers/local-cli/status",
                        Value::Null,
                        timeout,
                    )
                    .await;
                let quota_res = engine
                    .dispatch_json_timeout(
                        "GET",
                        "/api/providers/local-cli/quotas",
                        Value::Null,
                        timeout,
                    )
                    .await;
                let _ = this.update(cx, |page, cx| {
                    match cli_res {
                        Ok(v) => {
                            page.cli_sources = parse_cli_sources(&v);
                            page.cli_state = SectionLoadState::Ready;
                        }
                        Err(e) => {
                            page.cli_state = SectionLoadState::Failed(e.into());
                        }
                    }
                    if let Ok(q) = quota_res {
                        page.cli_quotas = parse_cli_quota_buckets(&q);
                    }
                    cx.notify();
                });
                mark_done(&rem);
            })
            .detach();
        }

        {
            let engine = self.engine.clone();
            let rem = remaining.clone();
            cx.spawn(async move |this, cx| {
                let (pos_cfg, pos_st) = engine
                    .spawn_bg({
                        let eng = engine.clone();
                        async move {
                            #[cfg(all(feature = "engine", not(feature = "no-engine")))]
                            {
                                tokio::join!(
                                    eng.dispatch_json_timeout(
                                        "GET",
                                        "/api/desktop/pos-config",
                                        Value::Null,
                                        timeout
                                    ),
                                    eng.dispatch_json_timeout(
                                        "GET",
                                        "/api/pos/status",
                                        Value::Null,
                                        timeout
                                    )
                                )
                            }
                            #[cfg(any(not(feature = "engine"), feature = "no-engine"))]
                            {
                                let a = eng
                                    .dispatch_json_timeout(
                                        "GET",
                                        "/api/desktop/pos-config",
                                        Value::Null,
                                        timeout,
                                    )
                                    .await;
                                let b = eng
                                    .dispatch_json_timeout(
                                        "GET",
                                        "/api/pos/status",
                                        Value::Null,
                                        timeout,
                                    )
                                    .await;
                                (a, b)
                            }
                        }
                    })
                    .await
                    .unwrap_or_else(|_| {
                        (
                            Err("POS config task dropped".to_string()),
                            Err("POS status task dropped".to_string()),
                        )
                    });
                let _ = cx.update_window(win, |_, window, app| {
                    let _ = this.update(app, |page, cx| {
                        let mut err_msg: Option<String> = None;
                        match pos_cfg {
                            Ok(v) => {
                                let d = v.get("data").unwrap_or(&v);
                                if let Some(h) = d.get("hostUrl").and_then(|s| s.as_str()) {
                                    page.pos_host_input.update(cx, |st, cx| {
                                        st.set_value(h.to_string(), window, cx)
                                    });
                                }
                                if let Some(k) = d.get("apiKey").and_then(|s| s.as_str()) {
                                    page.pos_key_input.update(cx, |st, cx| {
                                        st.set_value(k.to_string(), window, cx)
                                    });
                                }
                                if let Some(u) = d.get("username").and_then(|s| s.as_str()) {
                                    page.pos_user_input.update(cx, |st, cx| {
                                        st.set_value(u.to_string(), window, cx)
                                    });
                                }
                            }
                            Err(e) => err_msg = Some(e),
                        }
                        match pos_st {
                            Ok(v) => {
                                let d = v.get("data").unwrap_or(&v);
                                page.pos_status = PosStatusInfo {
                                    connected: d
                                        .get("connected")
                                        .and_then(|b| b.as_bool())
                                        .unwrap_or(false),
                                    store_name: d
                                        .get("store")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    operator_name: d
                                        .pointer("/operator/nama")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    message: d
                                        .get("message")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                };
                            }
                            Err(e) => {
                                if err_msg.is_none() {
                                    err_msg = Some(e);
                                }
                            }
                        }
                        page.pos_state = match err_msg {
                            Some(e) => SectionLoadState::Failed(e.into()),
                            None => SectionLoadState::Ready,
                        };
                        cx.notify();
                    });
                });
                mark_done(&rem);
            })
            .detach();
        }

        {
            let engine = self.engine.clone();
            let rem = remaining.clone();
            cx.spawn(async move |this, cx| {
                let (msg_cfg, msg_st) = engine
                    .spawn_bg({
                        let eng = engine.clone();
                        async move {
                            #[cfg(all(feature = "engine", not(feature = "no-engine")))]
                            {
                                tokio::join!(
                                    eng.dispatch_json_timeout(
                                        "GET",
                                        "/api/messaging/config",
                                        Value::Null,
                                        timeout
                                    ),
                                    eng.dispatch_json_timeout(
                                        "GET",
                                        "/api/messaging/status",
                                        Value::Null,
                                        timeout
                                    )
                                )
                            }
                            #[cfg(any(not(feature = "engine"), feature = "no-engine"))]
                            {
                                let a = eng
                                    .dispatch_json_timeout(
                                        "GET",
                                        "/api/messaging/config",
                                        Value::Null,
                                        timeout,
                                    )
                                    .await;
                                let b = eng
                                    .dispatch_json_timeout(
                                        "GET",
                                        "/api/messaging/status",
                                        Value::Null,
                                        timeout,
                                    )
                                    .await;
                                (a, b)
                            }
                        }
                    })
                    .await
                    .unwrap_or_else(|_| {
                        (
                            Err("Messaging config task dropped".to_string()),
                            Err("Messaging status task dropped".to_string()),
                        )
                    });
                let _ = cx.update_window(win, |_, window, app| {
                    let _ = this.update(app, |page, cx| {
                        let mut err_msg: Option<String> = None;
                        match msg_cfg {
                            Ok(v) => {
                                let tg = v.get("telegram").unwrap_or(&v);
                                page.msg_enabled = tg
                                    .get("enabled")
                                    .and_then(|b| b.as_bool())
                                    .unwrap_or(false);
                                if let Some(t) = tg.get("botToken").and_then(|s| s.as_str()) {
                                    page.msg_token_input.update(cx, |st, cx| {
                                        st.set_value(t.to_string(), window, cx)
                                    });
                                }
                                if let Some(u) = tg.get("allowedUserId").and_then(|s| s.as_str()) {
                                    page.msg_user_input.update(cx, |st, cx| {
                                        st.set_value(u.to_string(), window, cx)
                                    });
                                }
                                if let Some(f) = tg.get("targetFolder").and_then(|s| s.as_str()) {
                                    page.msg_folder_input.update(cx, |st, cx| {
                                        st.set_value(f.to_string(), window, cx)
                                    });
                                }
                            }
                            Err(e) => err_msg = Some(e),
                        }
                        match msg_st {
                            Ok(v) => {
                                let tg = v.get("telegram").unwrap_or(&v);
                                let wa = v.get("whatsapp").unwrap_or(&Value::Null);
                                page.msg_status = MessagingStatusInfo {
                                    telegram_connected: tg
                                        .get("connected")
                                        .and_then(|b| b.as_bool())
                                        .unwrap_or(false),
                                    bot_username: tg
                                        .get("botUsername")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    whatsapp_connected: wa
                                        .get("connected")
                                        .and_then(|b| b.as_bool())
                                        .unwrap_or(false),
                                    whatsapp_phone: wa
                                        .get("phoneNumber")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                };
                            }
                            Err(e) => {
                                if err_msg.is_none() {
                                    err_msg = Some(e);
                                }
                            }
                        }
                        page.messaging_state = match err_msg {
                            Some(e) => SectionLoadState::Failed(e.into()),
                            None => SectionLoadState::Ready,
                        };
                        cx.notify();
                    });
                });
                mark_done(&rem);
            })
            .detach();
        }

        {
            let engine = self.engine.clone();
            let rem = remaining.clone();
            cx.spawn(async move |this, cx| {
                let (settings, acc_res) = engine
                    .spawn_bg({
                        let eng = engine.clone();
                        async move {
                            let eng_s = eng.clone();
                            let settings_fut = async move {
                                let eng_inner = eng_s.clone();
                                eng_s
                                    .spawn_blocking(move || eng_inner.engine().read_settings())
                                    .await
                                    .unwrap_or(Value::Null)
                            };
                            let acc_fut = eng.dispatch_json_timeout(
                                "GET",
                                "/api/account",
                                Value::Null,
                                timeout,
                            );
                            #[cfg(all(feature = "engine", not(feature = "no-engine")))]
                            {
                                tokio::join!(settings_fut, acc_fut)
                            }
                            #[cfg(any(not(feature = "engine"), feature = "no-engine"))]
                            {
                                (settings_fut.await, acc_fut.await)
                            }
                        }
                    })
                    .await
                    .unwrap_or_else(|_| (Value::Null, Err("Account task dropped".to_string())));
                let auto_prefs = parse_automation_prefs(&settings);
                let saved_account = settings.get("account").cloned().unwrap_or(Value::Null);
                let _ = this.update(cx, |page, cx| {
                    page.automation = auto_prefs;
                    let mut accounts_list = Vec::new();
                    let mut active_id = None;
                    match acc_res {
                        Ok(v) => {
                            active_id = v
                                .get("activeAccountId")
                                .and_then(|s| s.as_str())
                                .map(|s| s.to_string());
                            if let Some(arr) = v.get("accounts").and_then(|a| a.as_array()) {
                                for item in arr {
                                    let id = item
                                        .get("id")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    let email = item
                                        .get("email")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    if !email.is_empty() {
                                        accounts_list.push(AccountProfile {
                                            id,
                                            email,
                                            name: String::new(),
                                            plan: "Connected Account".to_string(),
                                        });
                                    }
                                }
                            }
                            page.account_state = SectionLoadState::Ready;
                        }
                        Err(e) => {
                            page.account_state = SectionLoadState::Failed(e.into());
                        }
                    }
                    page.stored_accounts = accounts_list.clone();
                    if let Some(email) = saved_account.get("email").and_then(|s| s.as_str()) {
                        if !email.trim().is_empty() {
                            page.active_account = Some(AccountProfile {
                                id: "local".to_string(),
                                email: email.to_string(),
                                name: saved_account
                                    .get("name")
                                    .and_then(|s| s.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                plan: saved_account
                                    .get("plan")
                                    .and_then(|s| s.as_str())
                                    .unwrap_or("Workstation Pro")
                                    .to_string(),
                            });
                        }
                    } else if let Some(aid) = active_id {
                        page.active_account = accounts_list.into_iter().find(|a| a.id == aid);
                    }
                    cx.notify();
                });
                mark_done(&rem);
            })
            .detach();
        }

        crate::engine_api::perf::record_metric(
            "ui.settings.refresh_all.sync",
            sync_started.elapsed().as_secs_f64() * 1000.0,
            None,
        );
    }

    fn active_section_state(&self) -> &SectionLoadState {
        match self.active_tab {
            SettingsTab::Models => &self.providers_state,
            SettingsTab::Cli => &self.cli_state,
            SettingsTab::Apps => &self.pos_state,
            SettingsTab::Mcp => &self.mcp_state,
            SettingsTab::Pairing => &self.pairing_state,
            SettingsTab::Automation | SettingsTab::Account => &self.account_state,
            SettingsTab::Messaging => &self.messaging_state,
        }
    }

    fn set_banner(&mut self, ok: bool, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status_banner = Some((ok, msg.into()));
        cx.notify();
    }

    fn open_new_provider_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_provider_id = None;
        self.selected_preset = "openai".to_string();
        self.selected_models = vec!["gpt-4o".to_string()];
        self.fetched_models.clear();
        self.prov_free_only = false;
        self.provider_test_msg = None;
        self.prov_model_search_input
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.prov_name_input
            .update(cx, |st, cx| st.set_value("OpenAI".to_string(), window, cx));
        self.prov_url_input.update(cx, |st, cx| {
            st.set_value("https://api.openai.com/v1".to_string(), window, cx)
        });
        self.prov_key_input
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.prov_model_input
            .update(cx, |st, cx| st.set_value("gpt-4o".to_string(), window, cx));
        self.show_provider_form = true;
        cx.notify();
    }

    fn open_edit_provider_form(
        &mut self,
        item: &ProviderItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing_provider_id = Some(item.id.clone());
        self.selected_preset = item.provider_type.clone();
        self.selected_models = if !item.models.is_empty() {
            item.models.clone()
        } else if !item.model.is_empty() {
            vec![item.model.clone()]
        } else {
            Vec::new()
        };
        self.fetched_models = self.selected_models.clone();
        self.prov_free_only = false;
        self.provider_test_msg = None;
        self.prov_model_search_input
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.prov_name_input
            .update(cx, |st, cx| st.set_value(item.name.clone(), window, cx));
        self.prov_url_input
            .update(cx, |st, cx| st.set_value(item.base_url.clone(), window, cx));
        self.prov_key_input
            .update(cx, |st, cx| st.set_value(item.api_key.clone(), window, cx));
        self.prov_model_input
            .update(cx, |st, cx| st.set_value(item.model.clone(), window, cx));
        self.show_provider_form = true;
        cx.notify();
    }

    fn toggle_selected_model(&mut self, mid: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pos) = self.selected_models.iter().position(|m| m == &mid) {
            self.selected_models.remove(pos);
        } else {
            self.selected_models.push(mid);
        }
        let primary = self.selected_models.first().cloned().unwrap_or_default();
        self.prov_model_input
            .update(cx, |st, cx| st.set_value(primary, window, cx));
        cx.notify();
    }

    fn move_selected_model(&mut self, idx: usize, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.selected_models.len();
        let next = idx as isize + delta;
        if next < 0 || next as usize >= len {
            return;
        }
        self.selected_models.swap(idx, next as usize);
        if let Some(primary) = self.selected_models.first().cloned() {
            self.prov_model_input
                .update(cx, |st, cx| st.set_value(primary, window, cx));
        }
        cx.notify();
    }

    fn select_all_free_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut added = 0usize;
        for m in &self.fetched_models {
            if is_free_model(m) && !self.selected_models.contains(m) {
                self.selected_models.push(m.clone());
                added += 1;
            }
        }
        if let Some(primary) = self.selected_models.first().cloned() {
            self.prov_model_input
                .update(cx, |st, cx| st.set_value(primary, window, cx));
        }
        if added > 0 {
            self.set_banner(true, format!("Added {} free models to routing pool.", added), cx);
        } else {
            cx.notify();
        }
    }

    fn move_provider_priority(&mut self, idx: usize, delta: isize, cx: &mut Context<Self>) {
        let len = self.providers.len();
        let next = idx as isize + delta;
        if next < 0 || next as usize >= len {
            return;
        }
        let target_idx = next as usize;
        self.providers.swap(idx, target_idx);
        let a_id = self.providers[idx].id.clone();
        let a_prio = (idx + 1) as u64;
        let b_id = self.providers[target_idx].id.clone();
        let b_prio = (target_idx + 1) as u64;
        self.providers[idx].priority = a_prio;
        self.providers[target_idx].priority = b_prio;
        cx.notify();

        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let _ = engine
                .dispatch_json(
                    "PUT",
                    &format!("/api/providers/{}/state", a_id),
                    json!({ "priority": a_prio }),
                )
                .await;
            let _ = engine
                .dispatch_json(
                    "PUT",
                    &format!("/api/providers/{}/state", b_id),
                    json!({ "priority": b_prio }),
                )
                .await;
            let _ = this.update(cx, |_, cx| {
                cx.emit(SettingsPageEvent::ProviderUpdated);
            });
        })
        .detach();
    }

    fn ping_provider_card(&mut self, item: &ProviderItem, cx: &mut Context<Self>) {
        let pid = item.id.clone();
        let pname = item.name.clone();
        self.prov_ping_busy = Some(pid.clone());
        cx.notify();
        let payload = json!({
            "type": item.provider_type,
            "baseUrl": item.base_url,
            "apiKey": item.api_key,
            "model": item.model,
        });
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", "/api/providers/test", payload)
                .await;
            let _ = this.update(cx, |page, cx| {
                page.prov_ping_busy = None;
                match res {
                    Ok(v) => {
                        let ok = v.get("ok").and_then(|b| b.as_bool()).unwrap_or(true);
                        let msg = v
                            .get("message")
                            .or_else(|| v.get("error"))
                            .and_then(|s| s.as_str())
                            .unwrap_or(if ok { "Connection OK" } else { "Connection failed" });
                        page.set_banner(ok, format!("{}: {}", pname, msg), cx);
                    }
                    Err(e) => page.set_banner(false, format!("{}: {}", pname, e), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_preset(
        &mut self,
        preset_id: &str,
        label: &str,
        default_url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_preset = preset_id.to_string();
        if self.editing_provider_id.is_none() {
            self.prov_name_input
                .update(cx, |st, cx| st.set_value(label.to_string(), window, cx));
        }
        self.prov_url_input
            .update(cx, |st, cx| st.set_value(default_url.to_string(), window, cx));
        cx.notify();
    }

    fn save_provider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.prov_name_input.read(cx).value().trim().to_string();
        let base_url = self.prov_url_input.read(cx).value().trim().to_string();
        let api_key = self.prov_key_input.read(cx).value().trim().to_string();
        let model = if let Some(first) = self.selected_models.first() {
            first.clone()
        } else {
            self.prov_model_input.read(cx).value().trim().to_string()
        };
        if name.is_empty() {
            self.set_banner(false, "Provider name is required.", cx);
            return;
        }
        let primary_model = if model.is_empty() {
            "gpt-4o".to_string()
        } else {
            model
        };
        let mut models_to_save = self.selected_models.clone();
        if models_to_save.is_empty() {
            models_to_save.push(primary_model.clone());
        }
        let payload = json!({
            "name": name,
            "type": self.selected_preset,
            "baseUrl": base_url,
            "apiKey": api_key,
            "model": primary_model,
            "models": models_to_save,
        });
        let engine = self.engine.clone();
        let editing = self.editing_provider_id.clone();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let res = if let Some(id) = editing {
                engine
                    .dispatch_json("PUT", &format!("/api/providers/{}", id), payload)
                    .await
            } else {
                engine
                    .dispatch_json("POST", "/api/providers", payload)
                    .await
            };
            let refreshed = engine
                .dispatch_json("GET", "/api/providers", Value::Null)
                .await;
            let _ = cx.update_window(win, |_, _, app| {
                let _ = this.update(app, |page, cx| {
                    match res {
                        Ok(_) => {
                            page.show_provider_form = false;
                            page.editing_provider_id = None;
                            page.set_banner(true, "Provider configuration saved.", cx);
                            cx.emit(SettingsPageEvent::ProviderUpdated);
                        }
                        Err(e) => page.set_banner(false, e, cx),
                    }
                    if let Ok(v) = refreshed {
                        page.providers = parse_providers_list(&v);
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn toggle_provider_active(&mut self, id: String, active: bool, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let _ = engine
                .dispatch_json(
                    "PUT",
                    &format!("/api/providers/{}/state", id),
                    json!({ "active": active }),
                )
                .await;
            let refreshed = engine
                .dispatch_json("GET", "/api/providers", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                if let Ok(v) = refreshed {
                    page.providers = parse_providers_list(&v);
                }
                cx.emit(SettingsPageEvent::ProviderUpdated);
                cx.notify();
            });
        })
        .detach();
    }

    fn delete_provider(&mut self, id: String, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("DELETE", &format!("/api/providers/{}", id), Value::Null)
                .await;
            let refreshed = engine
                .dispatch_json("GET", "/api/providers", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                match res {
                    Ok(_) => page.set_banner(true, format!("Removed provider {}.", id), cx),
                    Err(e) => page.set_banner(false, e, cx),
                }
                if let Ok(v) = refreshed {
                    page.providers = parse_providers_list(&v);
                }
                cx.emit(SettingsPageEvent::ProviderUpdated);
                cx.notify();
            });
        })
        .detach();
    }

    fn fetch_models_for_form(&mut self, cx: &mut Context<Self>) {
        let payload = json!({
            "type": self.selected_preset,
            "baseUrl": self.prov_url_input.read(cx).value().trim().to_string(),
            "apiKey": self.prov_key_input.read(cx).value().trim().to_string(),
        });
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", "/api/providers/fetch-models", payload)
                .await;
            let _ = this.update(cx, |page, cx| {
                match res {
                    Ok(v) => {
                        let list = v
                            .get("models")
                            .or_else(|| v.get("data"))
                            .and_then(|a| a.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| {
                                        x.as_str()
                                            .map(|s| s.to_string())
                                            .or_else(|| {
                                                x.get("id")
                                                    .and_then(|s| s.as_str())
                                                    .map(|s| s.to_string())
                                            })
                                    })
                                    .take(500)
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        let count = list.len();
                        page.fetched_models = list;
                        page.set_banner(true, format!("Fetched {} models.", count), cx);
                    }
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn test_provider_form(&mut self, cx: &mut Context<Self>) {
        let payload = json!({
            "type": self.selected_preset,
            "baseUrl": self.prov_url_input.read(cx).value().trim().to_string(),
            "apiKey": self.prov_key_input.read(cx).value().trim().to_string(),
            "model": self.prov_model_input.read(cx).value().trim().to_string(),
        });
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", "/api/providers/test", payload)
                .await;
            let _ = this.update(cx, |page, cx| {
                match res {
                    Ok(v) => {
                        let ok = v.get("success").and_then(|b| b.as_bool()).unwrap_or(true);
                        let msg = v
                            .get("reply")
                            .or_else(|| v.get("error"))
                            .and_then(|s| s.as_str())
                            .unwrap_or(if ok { "Connection verified" } else { "Test failed" })
                            .to_string();
                        page.provider_test_msg = Some((ok, msg.into()));
                    }
                    Err(e) => {
                        page.provider_test_msg = Some((false, e.into()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn activate_cli_source(
        &mut self,
        target: String,
        model: String,
        already_connected: bool,
        cx: &mut Context<Self>,
    ) {
        if self.cli_busy {
            return;
        }
        self.cli_busy = true;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let connect_after = if already_connected || target == "9router" || target == "opencode" {
                true
            } else {
                let harvest_res = engine
                    .dispatch_json(
                        "POST",
                        "/api/providers/local-cli/signin",
                        json!({ "source": target }),
                    )
                    .await;
                harvest_res
                    .as_ref()
                    .ok()
                    .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
                    .unwrap_or(false)
            };

            if connect_after {
                let target_opt = target.clone();
                let _ = this.update(cx, |page, cx| {
                    for s in &mut page.cli_sources {
                        s.active = s.id == target_opt;
                    }
                    cx.notify();
                });
                let action_res = engine
                    .dispatch_json(
                        "POST",
                        "/api/providers/local-cli/connect",
                        json!({ "target": target, "model": model }),
                    )
                    .await;
                let _ = this.update(cx, |page, cx| {
                    page.cli_busy = false;
                    match action_res {
                        Ok(v) => {
                            let msg = v
                                .get("message")
                                .or_else(|| v.pointer("/data/message"))
                                .or_else(|| v.pointer("/data/model"))
                                .and_then(|s| s.as_str())
                                .map(|m| m.to_string())
                                .unwrap_or_else(|| format!("Activated {}.", target));
                            page.set_banner(true, msg, cx);
                            cx.emit(SettingsPageEvent::ProviderUpdated);
                        }
                        Err(e) => page.set_banner(false, e, cx),
                    }
                    cx.notify();
                });
                return;
            }

            if matches!(target.as_str(), "codex" | "claude" | "kiro") {
                let start_res = engine
                    .dispatch_json(
                        "POST",
                        "/api/providers/local-cli/oauth/start",
                        json!({ "target": target, "openBrowser": true }),
                    )
                    .await;
                match start_res {
                    Ok(v) => {
                        let req_id = v
                            .pointer("/data/requestId")
                            .or_else(|| v.get("requestId"))
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string();
                        if req_id.is_empty() {
                            let _ = this.update(cx, |page, cx| {
                                page.cli_busy = false;
                                page.set_banner(false, "Failed to start browser OAuth flow.", cx);
                                cx.notify();
                            });
                            return;
                        }
                        let _ = this.update(cx, |page, cx| {
                            page.cli_busy = false;
                            page.set_banner(
                                true,
                                format!("Opened browser to sign in to {}...", target),
                                cx,
                            );
                            cx.notify();
                        });
                        for _ in 0..120 {
                            let poll_res = engine
                                .dispatch_json(
                                    "POST",
                                    "/api/providers/local-cli/oauth/status",
                                    json!({ "requestId": req_id }),
                                )
                                .await;
                            let status_str = poll_res
                                .as_ref()
                                .ok()
                                .and_then(|d| {
                                    d.pointer("/data/status")
                                        .or_else(|| d.get("status"))
                                        .and_then(|s| s.as_str())
                                })
                                .unwrap_or("pending")
                                .to_string();
                            if status_str == "success" {
                                let _ = engine
                                    .dispatch_json(
                                        "POST",
                                        "/api/providers/local-cli/connect",
                                        json!({ "target": target, "model": model }),
                                    )
                                    .await;
                                let status_res = engine
                                    .dispatch_json("GET", "/api/providers/local-cli/status", Value::Null)
                                    .await;
                                let quota_res = engine
                                    .dispatch_json("GET", "/api/providers/local-cli/quotas", Value::Null)
                                    .await;
                                let _ = this.update(cx, |page, cx| {
                                    if let Ok(st) = status_res {
                                        page.cli_sources = parse_cli_sources(&st);
                                    }
                                    if let Ok(q) = quota_res {
                                        page.cli_quotas = parse_cli_quota_buckets(&q);
                                    }
                                    page.set_banner(
                                        true,
                                        format!("Signed in and activated {}.", target),
                                        cx,
                                    );
                                    cx.emit(SettingsPageEvent::ProviderUpdated);
                                    cx.notify();
                                });
                                return;
                            }
                            if status_str == "error" {
                                let err_msg = poll_res
                                    .as_ref()
                                    .ok()
                                    .and_then(|d| {
                                        d.pointer("/data/message")
                                            .or_else(|| d.get("message"))
                                            .and_then(|s| s.as_str())
                                    })
                                    .unwrap_or("OAuth sign-in failed.")
                                    .to_string();
                                let _ = this.update(cx, |page, cx| {
                                    page.set_banner(false, err_msg, cx);
                                    cx.notify();
                                });
                                return;
                            }
                            let _ = engine
                                .spawn_blocking(|| {
                                    std::thread::sleep(std::time::Duration::from_millis(1000));
                                })
                                .await;
                        }
                        return;
                    }
                    Err(e) => {
                        let _ = this.update(cx, |page, cx| {
                            page.cli_busy = false;
                            page.set_banner(false, e, cx);
                            cx.notify();
                        });
                        return;
                    }
                }
            }

            let login_target = if target == "antigravity" {
                "antigravity-cli"
            } else {
                target.as_str()
            };
            let login_res = engine
                .dispatch_json(
                    "POST",
                    "/api/providers/local-cli/login",
                    json!({ "target": login_target }),
                )
                .await;
            let _ = this.update(cx, |page, cx| {
                page.cli_busy = false;
                match login_res {
                    Ok(v) => {
                        let msg = v
                            .pointer("/data/message")
                            .or_else(|| v.get("message"))
                            .and_then(|s| s.as_str())
                            .unwrap_or("Launched sign-in terminal window.")
                            .to_string();
                        page.set_banner(true, msg, cx);
                    }
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_cli_action(&mut self, path: &'static str, body: Value, cx: &mut Context<Self>) {
        if self.cli_busy {
            return;
        }
        self.cli_busy = true;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let action_res = engine.dispatch_json("POST", path, body).await;
            let status_res = engine
                .dispatch_json("GET", "/api/providers/local-cli/status", Value::Null)
                .await;
            let quota_res = engine
                .dispatch_json("GET", "/api/providers/local-cli/quotas", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                page.cli_busy = false;
                if let Ok(v) = status_res {
                    page.cli_sources = parse_cli_sources(&v);
                }
                if let Ok(q) = quota_res {
                    page.cli_quotas = parse_cli_quota_buckets(&q);
                }
                match action_res {
                    Ok(v) => {
                        let msg = v
                            .get("message")
                            .or_else(|| v.get("detail"))
                            .and_then(|s| s.as_str())
                            .unwrap_or("CLI sync completed.")
                            .to_string();
                        page.set_banner(true, msg, cx);
                    }
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_cli_quotas(&mut self, cx: &mut Context<Self>) {
        if self.cli_busy {
            return;
        }
        self.cli_busy = true;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let quota_res = engine
                .dispatch_json("GET", "/api/providers/local-cli/quotas", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                page.cli_busy = false;
                match quota_res {
                    Ok(q) => {
                        page.cli_quotas = parse_cli_quota_buckets(&q);
                        page.set_banner(true, "Rate limit windows refreshed.", cx);
                    }
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_cli_models(&mut self, target: String, cx: &mut Context<Self>) {
        if self.cli_model_lists.contains_key(&target) {
            return;
        }
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json(
                    "POST",
                    "/api/providers/local-cli/models",
                    json!({ "target": target }),
                )
                .await;
            let _ = this.update(cx, |page, cx| {
                if let Ok(v) = res {
                    let list: Vec<String> = v
                        .get("data")
                        .and_then(|d| d.get("models"))
                        .or_else(|| v.get("models"))
                        .and_then(|a| a.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|m| m.as_str().map(str::trim).filter(|s| !s.is_empty()))
                                .map(|s| s.to_string())
                                .collect()
                        })
                        .unwrap_or_default();
                    if !list.is_empty() {
                        page.cli_selected_models
                            .entry(target.clone())
                            .or_insert_with(|| list[0].clone());
                        page.cli_model_lists.insert(target, list);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn ping_cli_card(&mut self, target: String, model: String, cx: &mut Context<Self>) {
        if self.cli_ping_busy.is_some() {
            return;
        }
        self.cli_ping_busy = Some(target.clone());
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json(
                    "POST",
                    "/api/providers/local-cli/ping",
                    json!({ "target": target, "model": model }),
                )
                .await;
            let _ = this.update(cx, |page, cx| {
                page.cli_ping_busy = None;
                match res {
                    Ok(v) => {
                        let d = v.get("data").unwrap_or(&v);
                        let ok = d.get("success").and_then(|b| b.as_bool()).unwrap_or(true);
                        let ms = d.get("timeMs").and_then(|n| n.as_u64());
                        let msg = d
                            .get("message")
                            .and_then(|s| s.as_str())
                            .unwrap_or(if ok { "Bridge reachable" } else { "Ping failed" });
                        let full = match ms {
                            Some(t) => format!("{} ({} ms)", msg, t),
                            None => msg.to_string(),
                        };
                        page.set_banner(ok, full, cx);
                    }
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sign_out_cli(&mut self, source: String, cx: &mut Context<Self>) {
        if self.cli_busy {
            return;
        }
        self.cli_busy = true;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let del_res = engine
                .dispatch_json(
                    "DELETE",
                    &format!("/api/providers/local-cli/{}", source),
                    Value::Null,
                )
                .await;
            let status_res = engine
                .dispatch_json("GET", "/api/providers/local-cli/status", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                page.cli_busy = false;
                if let Ok(v) = status_res {
                    page.cli_sources = parse_cli_sources(&v);
                }
                page.cli_quotas.remove(&source);
                match del_res {
                    Ok(_) => page.set_banner(true, format!("Signed out of {}.", source), cx),
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_pos_config(&mut self, cx: &mut Context<Self>) {
        let payload = json!({
            "hostUrl": self.pos_host_input.read(cx).value().trim().to_string(),
            "apiKey": self.pos_key_input.read(cx).value().trim().to_string(),
            "username": self.pos_user_input.read(cx).value().trim().to_string(),
            "password": self.pos_pass_input.read(cx).value().trim().to_string(),
        });
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", "/api/desktop/pos-config", payload)
                .await;
            let _ = this.update(cx, |page, cx| {
                match res {
                    Ok(_) => page.set_banner(true, "ArunikaZen ERP credentials saved.", cx),
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_pos_action(&mut self, path: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let payload = json!({
            "hostUrl": self.pos_host_input.read(cx).value().trim().to_string(),
            "apiKey": self.pos_key_input.read(cx).value().trim().to_string(),
            "username": self.pos_user_input.read(cx).value().trim().to_string(),
            "password": self.pos_pass_input.read(cx).value().trim().to_string(),
        });
        let engine = self.engine.clone();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let res = engine.dispatch_json("POST", path, payload).await;
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| {
                    match res {
                        Ok(v) => {
                            let d = v.get("data").unwrap_or(&v);
                            if let Some(h) = d.get("hostUrl").and_then(|s| s.as_str()) {
                                page.pos_host_input
                                    .update(cx, |st, cx| st.set_value(h.to_string(), window, cx));
                            }
                            let connected = d
                                .get("connected")
                                .or_else(|| d.get("success"))
                                .and_then(|b| b.as_bool())
                                .unwrap_or(true);
                            let msg = d
                                .get("message")
                                .and_then(|s| s.as_str())
                                .unwrap_or(if connected { "Connection verified" } else { "Not detected" })
                                .to_string();
                            page.pos_status.connected = connected;
                            page.pos_status.message = msg.clone();
                            page.set_banner(connected, msg, cx);
                        }
                        Err(e) => page.set_banner(false, e, cx),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn toggle_automation_pref(&mut self, field: &'static str, cx: &mut Context<Self>) {
        match field {
            "auto_open_office" => self.automation.auto_open_office = !self.automation.auto_open_office,
            "auto_backup" => self.automation.auto_backup = !self.automation.auto_backup,
            "desktop_notification" => {
                self.automation.desktop_notification = !self.automation.desktop_notification
            }
            "smart_compaction" => self.automation.smart_compaction = !self.automation.smart_compaction,
            _ => {}
        }
        let patch = automation_prefs_patch(&self.automation);
        let eng = self.engine.clone();
        let _ = self.engine.spawn_blocking(move || {
            let _ = eng.engine().patch_settings(&patch);
        });
        self.set_banner(true, "Automation preferences updated.", cx);
    }

    fn test_desktop_notification(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json(
                    "POST",
                    "/api/desktop/notify",
                    json!({
                        "title": "Arunika Workstation",
                        "body": "Desktop OS notifications are active."
                    }),
                )
                .await;
            let _ = this.update(cx, |page, cx| match res {
                Ok(v) => {
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(false) {
                        let msg = v
                            .get("error")
                            .and_then(|s| s.as_str())
                            .unwrap_or("Failed to show desktop notification.");
                        page.set_banner(false, format!("Notification error: {}", msg), cx);
                    } else {
                        page.set_banner(true, "Test notification sent.", cx);
                    }
                }
                Err(e) => page.set_banner(false, format!("Notification error: {}", e), cx),
            });
        })
        .detach();
    }

    fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("GET", "/api/desktop/check-updates", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| match res {
                Ok(v) => {
                    let msg = v
                        .get("message")
                        .and_then(|s| s.as_str())
                        .or_else(|| v.get("latest_version").and_then(|s| s.as_str()))
                        .unwrap_or("Already on the latest version.");
                    let ok = v.get("status").and_then(|s| s.as_str()) != Some("error");
                    page.set_banner(ok, msg.to_string(), cx);
                }
                Err(e) => page.set_banner(false, format!("Update check failed: {}", e), cx),
            });
        })
        .detach();
    }

    fn backup_active_workspace(&mut self, cx: &mut Context<Self>) {
        let Some(ws) = self.engine.engine().active_workspace_root() else {
            self.set_banner(false, "Select an active workspace folder before backing up.", cx);
            return;
        };
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json(
                    "POST",
                    "/api/desktop/backup-folder",
                    json!({ "sourcePath": ws }),
                )
                .await;
            let _ = this.update(cx, |page, cx| match res {
                Ok(v) => {
                    if let Some(err) = v.get("error").and_then(|s| s.as_str()) {
                        page.set_banner(false, format!("Backup error: {}", err), cx);
                    } else {
                        let out = v
                            .get("backupPath")
                            .and_then(|s| s.as_str())
                            .unwrap_or("backup folder");
                        page.set_banner(true, format!("Workspace backed up to {}", out), cx);
                    }
                }
                Err(e) => page.set_banner(false, format!("Backup error: {}", e), cx),
            });
        })
        .detach();
    }

    fn check_whatsapp_qr(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("GET", "/api/messaging/whatsapp/qr", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| match res {
                Ok(v) => {
                    let status = v
                        .get("status")
                        .and_then(|s| s.as_str())
                        .unwrap_or("disconnected");
                    page.set_banner(
                        status == "connected",
                        format!("WhatsApp bridge status: {}.", status),
                        cx,
                    );
                }
                Err(e) => page.set_banner(false, format!("WhatsApp QR error: {}", e), cx),
            });
        })
        .detach();
    }

    fn save_messaging_config(&mut self, cx: &mut Context<Self>) {
        let payload = json!({
            "telegram": {
                "enabled": self.msg_enabled,
                "botToken": self.msg_token_input.read(cx).value().trim().to_string(),
                "allowedUserId": self.msg_user_input.read(cx).value().trim().to_string(),
                "targetFolder": self.msg_folder_input.read(cx).value().trim().to_string(),
            }
        });
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("PUT", "/api/messaging/config", payload)
                .await;
            let st_res = engine
                .dispatch_json("GET", "/api/messaging/status", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                if let Ok(v) = st_res {
                    let tg = v.get("telegram").unwrap_or(&v);
                    page.msg_status.telegram_connected = tg
                        .get("connected")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false);
                    page.msg_status.bot_username = tg
                        .get("botUsername")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_string();
                }
                match res {
                    Ok(_) => page.set_banner(true, "Messaging gateway configuration saved.", cx),
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn test_telegram_token(&mut self, cx: &mut Context<Self>) {
        let payload = json!({
            "platform": "telegram",
            "botToken": self.msg_token_input.read(cx).value().trim().to_string(),
        });
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", "/api/messaging/test", payload)
                .await;
            let _ = this.update(cx, |page, cx| {
                match res {
                    Ok(v) => {
                        let ok = v.get("ok").or_else(|| v.get("success")).and_then(|b| b.as_bool()).unwrap_or(true);
                        let msg = v
                            .get("username")
                            .and_then(|s| s.as_str())
                            .map(|u| format!("Verified bot @{}", u))
                            .or_else(|| v.get("error").and_then(|s| s.as_str()).map(|s| s.to_string()))
                            .unwrap_or_else(|| "Telegram token check finished.".to_string());
                        page.set_banner(ok, msg, cx);
                    }
                    Err(e) => page.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn browse_messaging_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let win = window.window_handle();
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Target Workspace Folder for Telegram Gateway".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(first) = paths.into_iter().next() {
                    let chosen = first.to_string_lossy().to_string();
                    let _ = cx.update_window(win, |_, window, app| {
                        let _ = this.update(app, |page, cx| {
                            page.msg_folder_input
                                .update(cx, |st, cx| st.set_value(chosen, window, cx));
                            cx.notify();
                        });
                    });
                }
            }
        })
        .detach();
    }

    fn save_local_account(&mut self, cx: &mut Context<Self>) {
        let email = self.acc_email_input.read(cx).value().trim().to_string();
        if email.is_empty() {
            self.set_banner(false, "Account email is required.", cx);
            return;
        }
        let name = self.acc_name_input.read(cx).value().trim().to_string();
        let plan = self.acc_plan_input.read(cx).value().trim().to_string();
        let clean_plan = if plan.is_empty() {
            "Workstation Pro".to_string()
        } else {
            plan
        };
        let patch = json!({
            "account": {
                "email": email,
                "name": name,
                "plan": clean_plan,
            }
        });
        let eng = self.engine.clone();
        let _ = self.engine.spawn_blocking(move || {
            let _ = eng.engine().patch_settings(&patch);
        });
        self.active_account = Some(AccountProfile {
            id: "local".to_string(),
            email: email.clone(),
            name,
            plan: clean_plan,
        });
        self.set_banner(true, format!("Signed in as {}.", email), cx);
    }

    fn sign_out_account(&mut self, cx: &mut Context<Self>) {
        let patch = json!({
            "account": Value::Null
        });
        let eng = self.engine.clone();
        let _ = self.engine.spawn_blocking(move || {
            let _ = eng.engine().patch_settings(&patch);
        });
        self.active_account = None;
        self.set_banner(true, "Signed out. Local offline mode active.", cx);
    }

    fn mcp_dir_qs(&self) -> String {
        let ws = self.workspace_path.to_string();
        if ws.trim().is_empty() {
            String::new()
        } else {
            format!(
                "?directory={}",
                crate::pages::knowledge::model::encode_dir_query(&ws)
            )
        }
    }

    fn load_mcp(&mut self, cx: &mut Context<Self>) {
        self.mcp_state = SectionLoadState::Loading;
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
            let mut auth = std::collections::HashMap::new();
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
            let _ = this.update(cx, |page, cx| {
                page.mcp_configs = configs;
                page.mcp_servers = servers;
                page.mcp_tools = tools;
                page.mcp_resources = resources;
                page.mcp_auth = auth;
                page.mcp_state = match load_err {
                    Some(e) => SectionLoadState::Failed(e.into()),
                    None => SectionLoadState::Ready,
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn load_pairing(&mut self, cx: &mut Context<Self>) {
        self.pairing_state = SectionLoadState::Loading;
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
                        page.pairing_state = SectionLoadState::Ready;
                    }
                    Err(e) => {
                        page.pairing_state = SectionLoadState::Failed(e.into());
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
                            page.pairing_state = SectionLoadState::Ready;
                            if let Some(status) = page.remote_status.as_mut() {
                                status.pending_challenges_count = page.pairing_challenges.len();
                            }
                            page.set_banner(
                                true,
                                format!("Pairing code generated for '{}'.", ch.label),
                                cx,
                            );
                        } else {
                            page.set_banner(false, "Unexpected pairing response.", cx);
                        }
                    }
                    Err(e) => {
                        page.set_banner(
                            false,
                            format!("Failed to generate pairing code: {}", e),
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
                        page.set_banner(true, "Pairing code cancelled.", cx);
                    }
                    Err(e) => {
                        page.set_banner(
                            false,
                            format!("Failed to cancel pairing code: {}", e),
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
                        page.set_banner(true, format!("Revoked access for '{}'.", name), cx);
                    }
                    Err(e) => {
                        page.set_banner(false, format!("Failed to revoke device: {}", e), cx);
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
                        page.set_banner(true, "Remote access disabled globally.", cx);
                    }
                    Err(e) => {
                        page.set_banner(
                            false,
                            format!("Failed to disable remote access: {}", e),
                            cx,
                        );
                    }
                }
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
        self.mcp_form_name_input.update(cx, |st, cx| {
            st.set_value(item.name.clone(), window, cx)
        });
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
            let _ = this.update(cx, |page, cx| {
                page.mcp_show_form = false;
                page.mcp_editing_name = None;
                page.set_banner(true, format!("Saved MCP server '{}'.", saved_name), cx);
                page.load_mcp(cx);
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
            let _ = this.update(cx, |page, cx| {
                page.set_banner(
                    true,
                    format!("{} MCP server '{}'.", label, name),
                    cx,
                );
                page.load_mcp(cx);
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
            let _ = this.update(cx, |page, cx| {
                if page.mcp_editing_name.as_deref() == Some(name.as_str()) {
                    page.mcp_show_form = false;
                    page.mcp_editing_name = None;
                }
                page.mcp_resource_preview = None;
                page.set_banner(true, format!("Removed MCP server '{}'.", name), cx);
                page.load_mcp(cx);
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
                    let _ = this.update(cx, |page, cx| {
                        page.mcp_busy_server = None;
                        page.set_banner(false, format!("OAuth start failed: {}", e), cx);
                        cx.notify();
                    });
                    return;
                }
            };
            if auth_url.is_empty() {
                let _ = this.update(cx, |page, cx| {
                    page.mcp_busy_server = None;
                    page.set_banner(
                        false,
                        "OAuth response did not include an authorization URL.",
                        cx,
                    );
                    cx.notify();
                });
                return;
            }
            let opened = this.update(cx, |page, cx| {
                cx.open_url(&auth_url);
                page.set_banner(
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
                    let _ = this.update(cx, |page, cx| {
                        page.mcp_busy_server = None;
                        page.mcp_auth.insert(name.clone(), true);
                        page.set_banner(true, format!("MCP server '{}' authorized.", name), cx);
                        page.load_mcp(cx);
                    });
                    return;
                }
            }
            let _ = this.update(cx, |page, cx| {
                page.mcp_busy_server = None;
                page.set_banner(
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
            let _ = this.update(cx, |page, cx| {
                match res {
                    Ok(_) => {
                        page.mcp_auth.insert(name.clone(), false);
                        page.set_banner(
                            true,
                            format!("Removed stored OAuth tokens for '{}'.", name),
                            cx,
                        );
                        page.load_mcp(cx);
                    }
                    Err(e) => page.set_banner(false, e, cx),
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
            let _ = this.update(cx, |page, cx| {
                page.mcp_resource_loading = None;
                match res {
                    Ok(v) => {
                        page.mcp_resource_preview = Some((label, format_resource_preview(&v)));
                    }
                    Err(e) => {
                        page.set_banner(false, format!("Resource read failed: {}", e), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_mcp_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_editing = self.mcp_editing_name.is_some();
        let is_local = self.mcp_form_mode == McpTransportKind::Local;
        let mode_local = Button::new("mcp-mode-local")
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
                    this.mcp_form_kv_input.update(cx, |st, cx| {
                        st.set_value(String::new(), window, cx)
                    });
                }
                cx.notify();
            }));
        let mode_remote = Button::new("mcp-mode-remote")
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
                    this.mcp_form_kv_input.update(cx, |st, cx| {
                        st.set_value(String::new(), window, cx)
                    });
                }
                cx.notify();
            }));
        let kv_label = if is_local {
            "Environment Variables (KEY=VALUE, one per line)"
        } else {
            "HTTP Headers (KEY=VALUE, one per line)"
        };
        Self::render_section_card(cx)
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
                    .child(Self::render_input_box(&self.mcp_form_name_input, cx)),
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
                        .child(Self::render_input_box(&self.mcp_form_command_input, cx))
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
                        .child(Self::render_input_box(&self.mcp_form_url_input, cx))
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
                            .child(Self::render_input_box(&self.mcp_form_timeout_input, cx)),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .h(px(38.))
                            .child(
                                Switch::new("mcp-form-enabled")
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
                        Button::new("mcp-form-cancel")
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
                        Button::new("mcp-form-save")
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
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_1()
                            .min_w(px(220.))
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
                                Switch::new(SharedString::from(format!("mcp-enable-{}", idx)))
                                    .checked(item.enabled)
                                    .on_change(cx.listener(move |this, checked, _, cx| {
                                        this.toggle_mcp_server(name_toggle.clone(), *checked, cx);
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("mcp-edit-{}", idx)))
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
                                            "mcp-disconnect-{}",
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
                                            "mcp-login-{}",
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
                                Button::new(SharedString::from(format!("mcp-remove-{}", idx)))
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
                                        "mcp-remove-cancel-{}",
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
                                        "mcp-remove-confirm-{}",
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

    fn render_mcp_servers_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut card = Self::render_section_card(cx).child(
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
                                .text_sm()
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
                                .child(format!("{} Servers", self.mcp_servers.len())),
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
            card = card.child(
                div()
                    .py_2()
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
            card = card.child(list);
        }
        card
    }

    fn render_mcp_tools_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                        .child(format!("{} Tools", self.mcp_tools.len())),
                ),
        );
        if self.mcp_tools.is_empty() {
            card = card.child(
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
            card = card.child(list);
        }
        card
    }

    fn render_mcp_resources_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                        .child(format!("{} Resources", self.mcp_resources.len())),
                ),
        );
        if self.mcp_resources.is_empty() {
            card = card.child(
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
                            Button::new(SharedString::from(format!("mcp-res-preview-{}", idx)))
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
            card = card.child(list);
        }
        if let Some((label, text)) = self.mcp_resource_preview.clone() {
            let copy_text = text.clone();
            card = card.child(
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
                                        Button::new("mcp-preview-copy")
                                            .icon(Icon::new(IconName::Copy).xsmall())
                                            .label("Copy")
                                            .ghost()
                                            .small()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .px_3()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.write_to_clipboard(
                                                    ClipboardItem::new_string(copy_text.clone()),
                                                );
                                                this.set_banner(
                                                    true,
                                                    "Copied resource preview to clipboard.",
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("mcp-preview-close")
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
                            .max_h(px(240.))
                            .overflow_y_scrollbar()
                            .text_size(px(11.))
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().secondary_foreground)
                            .child(text),
                    ),
            );
        }
        card
    }

    fn render_mcp_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div().v_flex().gap_4().w_full();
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
                        .gap_1()
                        .flex_1()
                        .min_w(px(260.))
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("MCP Servers"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Connect Arunika to local stdio or remote HTTP/SSE Model Context Protocol servers. Changes are saved to global arunika.json."),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .child(
                            Button::new("mcp-refresh")
                                .icon(Icon::new(IconName::RefreshCw).xsmall())
                                .label("Refresh")
                                .secondary()
                                .h(px(34.))
                                .px_4()
                                .rounded_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.load_mcp(cx);
                                })),
                        )
                        .child(
                            Button::new("mcp-add")
                                .icon(Icon::new(IconName::Plus).xsmall())
                                .label(if self.mcp_show_form {
                                    "Close Form"
                                } else {
                                    "Add Server"
                                })
                                .with_variant(add_variant)
                                .h(px(34.))
                                .px_4()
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
        if self.mcp_show_form {
            container = container.child(self.render_mcp_form(cx));
        }
        container = container.child(self.render_mcp_servers_card(cx));
        container = container.child(self.render_mcp_tools_card(cx));
        container = container.child(self.render_mcp_resources_card(cx));
        container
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
                                .child("Pairing & Remote Access"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Generate one-time pairing codes for trusted remote devices, review paired clients, and disable remote access in an emergency."),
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
                                .label("Refresh")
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
                            .child("Pairing Code Generator"),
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
                            .child("Device Label"),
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
                            .child("Code TTL"),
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
                            .child("Allowed Scopes"),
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
                            .child(format!(
                                "One-time codes expire after the selected TTL and allow at most {} pairing attempts.",
                                MAX_PAIRING_ATTEMPTS
                            )),
                    )
                    .child(
                        Button::new("pairing-generate")
                            .icon(Icon::new(AssetIcon::KeyRound).xsmall())
                            .label(if self.pairing_busy {
                                "Generating..."
                            } else {
                                "Generate Pairing Code"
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
                        .child("Active Pairing Codes"),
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
                        .child(format!("{} Active", self.pairing_challenges.len())),
                ),
        );
        if self.pairing_challenges.is_empty() {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No active pairing codes. Generate one above to pair a new device."),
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
                                    .child(format!("Attempts {}", attempts)),
                            ),
                    )
                    .child(
                        Button::new(SharedString::from(format!(
                            "pairing-challenge-cancel-{}",
                            idx
                        )))
                        .icon(Icon::new(IconName::Close).xsmall())
                        .label("Cancel Code")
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
                    .child("This code was created in another session and cannot be displayed here. Generate a new code to view it."),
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
                            .label("Copy Code")
                            .secondary()
                            .small()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .px_3()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    copy_code.clone(),
                                ));
                                this.set_banner(true, "Pairing code copied to clipboard.", cx);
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
                .child(format!("Expires in {} ({})", countdown, expiry))
                .child(format!("Attempts {}/{}", ch.attempts.min(MAX_PAIRING_ATTEMPTS), MAX_PAIRING_ATTEMPTS)),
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
                        .child("Paired Devices"),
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
                        .child(format!(
                            "{} Active / {} Total",
                            active_count,
                            self.pairing_devices.len()
                        )),
                ),
        );
        if self.pairing_devices.is_empty() {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No paired devices yet. Paired clients appear here with their token prefix and scopes; raw tokens are never shown."),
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
            .unwrap_or_else(|| "Never".to_string());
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
                                                .child("Revoked"),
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
                                    .child(format!("Token prefix: {}", dev.token_prefix)),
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
                                    .child(format!("Created: {}", created))
                                    .child(format!("Last used: {}", last_used)),
                            ),
                    )
                    .when(!dev.revoked, |d| {
                        d.child(
                            Button::new(SharedString::from(format!("pairing-device-revoke-{}", idx)))
                                .icon(Icon::new(AssetIcon::Trash).xsmall())
                                .label("Revoke")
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
                            .child(format!(
                                "Revoke access for '{}'? The device will need to pair again.",
                                dev.name
                            )),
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
                                .label("Cancel")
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
                                .label("Confirm Revoke")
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
                        .child("Remote Access"),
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
                        .child("Remote access status is unavailable."),
                );
            }
            Some(st) => {
                let mut meta = div()
                    .v_flex()
                    .gap_1()
                    .text_size(px(11.))
                    .text_color(cx.theme().secondary_foreground)
                    .font_features(tabular_nums())
                    .child(format!("Bind Host: {}", st.bind_hostname))
                    .child(format!(
                        "Require Pairing: {}",
                        if st.require_pairing { "Yes" } else { "No" }
                    ))
                    .child(format!(
                        "Auth Configured: {}",
                        if st.auth_configured { "Yes" } else { "No" }
                    ))
                    .child(format!("Paired Devices: {}", st.paired_devices_count))
                    .child(format!(
                        "Pending Challenges: {}",
                        st.pending_challenges_count
                    ));
                if let Some(url) = st.listen_url.as_ref().filter(|s| !s.trim().is_empty()) {
                    meta = meta.child(format!("Listen URL: {}", url));
                }
                if let Some(url) = st.public_url.as_ref().filter(|s| !s.trim().is_empty()) {
                    meta = meta.child(format!("Public URL: {}", url));
                }
                if !st.allowed_origins.is_empty() {
                    meta = meta.child(format!("Allowed Origins: {}", st.allowed_origins.join(", ")));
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
                                        .child("Disable remote access for all clients? Paired devices keep their credentials until revoked."),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .flex_shrink_0()
                                        .child(
                                            Button::new("remote-disable-cancel")
                                                .label("Cancel")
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
                                                .label("Confirm Disable")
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
                                        .child("Emergency control: disable the remote access listener immediately without deleting paired devices."),
                                )
                                .child(
                                    Button::new("remote-disable")
                                        .icon(Icon::new(AssetIcon::Lock).xsmall())
                                        .label(if self.remote_busy {
                                            "Disabling..."
                                        } else {
                                            "Disable Remote Access"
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
                            .child("Remote access is currently disabled."),
                    );
                }
            }
        }
        card
    }

    fn render_section_card(cx: &App) -> gpui_kit::Div {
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

    fn render_input_box(state: &Entity<InputState>, cx: &App) -> impl IntoElement {
        crate::components::rounded_input_box(state, cx).h(px(38.))
    }

    fn render_secret_input_box(state: &Entity<InputState>, cx: &App) -> impl IntoElement {
        div()
            .h(px(38.))
            .w_full()
            .h_flex()
            .items_center()
            .px_2p5()
            .rounded_lg()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().input)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(state)
                        .appearance(false)
                        .bordered(false)
                        .mask_toggle(),
                ),
            )
    }

    fn render_models_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div().v_flex().gap_4().w_full();

        container = container.child(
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
                                .child(Icon::new(IconName::Cpu).size_4())
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child("Language Model Routing & Provider Catalogs"),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Manage provider credentials, API endpoints, and fallback model priority order."),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .child(
                            icon_pill_button(
                                "settings-refresh-providers",
                                IconName::RefreshCw,
                                "Refresh Providers",
                            )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.refresh_all(window, cx);
                                })),
                        )
                        .when(!self.show_provider_form, |this| {
                            this.child(
                                primary_pill_button("settings-add-provider", "Add Provider")
                                    .icon(Icon::new(IconName::Plus).xsmall())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_new_provider_form(window, cx);
                                    })),
                            )
                        }),
                ),
        );

        if self.show_provider_form {
            let search_q = self
                .prov_model_search_input
                .read(cx)
                .value()
                .trim()
                .to_ascii_lowercase();
            let mut catalog: Vec<String> = Vec::new();
            for m in &self.selected_models {
                if !catalog.contains(m) {
                    catalog.push(m.clone());
                }
            }
            for m in &self.fetched_models {
                if !catalog.contains(m) {
                    catalog.push(m.clone());
                }
            }
            let total_catalog = catalog.len();
            let filtered_catalog: Vec<String> = catalog
                .into_iter()
                .filter(|m| !self.prov_free_only || is_free_model(m))
                .filter(|m| search_q.is_empty() || m.to_ascii_lowercase().contains(&search_q))
                .collect();
            let header_name = self.prov_name_input.read(cx).value().to_string();
            let header_url = self.prov_url_input.read(cx).value().to_string();

            let mut form = Self::render_section_card(cx).gap_4().p_5();
            form = form.child(
                div()
                    .h_flex()
                    .items_start()
                    .justify_between()
                    .gap_3()
                    .pb_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .v_flex()
                            .gap_0p5()
                            .min_w_0()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(AssetIcon::SlidersHorizontal)
                                            .size_3p5()
                                            .text_color(cx.theme().secondary_foreground),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child(if self.editing_provider_id.is_some() {
                                                format!("Configure Provider: {}", header_name)
                                            } else {
                                                "Add Model Provider".to_string()
                                            }),
                                    ),
                            )
                            .when(!header_url.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(header_url),
                                )
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Select Active Models & Routing"),
                            )
                            .child(
                                Button::new("prov-form-close")
                                    .icon(Icon::new(IconName::Close).xsmall())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_provider_form = false;
                                        this.editing_provider_id = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            );

            let mut presets_row = div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .p_1()
                .rounded_full()
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().border);
            for (pid, label, default_url) in provider_presets() {
                let selected = self.selected_preset == *pid;
                let pid_s = (*pid).to_string();
                let label_s = (*label).to_string();
                let url_s = (*default_url).to_string();
                presets_row = presets_row.child(
                    Button::new(SharedString::from(format!("preset-{}", pid_s)))
                        .label(*label)
                        .with_variant(if selected {
                            gpui_kit::component::button::ButtonVariant::Secondary
                        } else {
                            gpui_kit::component::button::ButtonVariant::Ghost
                        })
                        .h(px(30.))
                        .px_3()
                        .rounded(ButtonRounded::Size(px(999.)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_preset(&pid_s, &label_s, &url_s, window, cx);
                        })),
                );
            }
            form = form.child(presets_row);

            form = form.child(
                div()
                    .v_flex()
                    .gap_3()
                    .child(
                        div()
                            .h_flex()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child("Display Name"),
                                    )
                                    .child(Self::render_input_box(&self.prov_name_input, cx)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child("Base URL"),
                                    )
                                    .child(Self::render_input_box(&self.prov_url_input, cx)),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child("API Key"),
                                    )
                                    .child(Self::render_secret_input_box(&self.prov_key_input, cx)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child("Primary Model Override"),
                                    )
                                    .child(Self::render_input_box(&self.prov_model_input, cx)),
                            ),
                    ),
            );

            let mut routing_chips = div().h_flex().flex_wrap().gap_2();
            if self.selected_models.is_empty() {
                routing_chips = routing_chips.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("No models selected yet. Click models below to build your routing pool."),
                );
            } else {
                for (r_ix, mid) in self.selected_models.iter().enumerate() {
                    let mid_rm = mid.clone();
                    let badge = if r_ix == 0 {
                        "Primary".to_string()
                    } else {
                        format!("Fallback {}", r_ix)
                    };
                    routing_chips = routing_chips.child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(if r_ix == 0 {
                                cx.theme().input
                            } else {
                                cx.theme().border
                            })
                            .child(
                                Icon::new(AssetIcon::GripVertical)
                                    .size_3()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_features(tabular_nums())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("#{}", r_ix + 1)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_medium()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().foreground)
                                    .max_w(px(190.))
                                    .truncate()
                                    .child(mid.clone()),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py(px(1.))
                                    .rounded_sm()
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .text_size(px(10.))
                                    .text_color(cx.theme().secondary_foreground)
                                    .child(badge),
                            )
                            .child(
                                Button::new(SharedString::from(format!("rm-up-{}", r_ix)))
                                    .icon(Icon::new(IconName::ChevronUp).size_3())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.move_selected_model(r_ix, -1, window, cx);
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("rm-dn-{}", r_ix)))
                                    .icon(Icon::new(IconName::ChevronDown).size_3())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.move_selected_model(r_ix, 1, window, cx);
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("rm-x-{}", r_ix)))
                                    .icon(Icon::new(IconName::Close).size_3())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.toggle_selected_model(mid_rm.clone(), window, cx);
                                    })),
                            ),
                    );
                }
            }

            form = form.child(
                div()
                    .v_flex()
                    .gap_3()
                    .p_4()
                    .rounded_xl()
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
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(AssetIcon::Sparkles)
                                            .size_3p5()
                                            .text_color(cx.theme().secondary_foreground),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .font_features(tabular_nums())
                                            .child(format!(
                                                "Active Model Routing Priority ({} selected)",
                                                self.selected_models.len()
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Use arrows to adjust priority order"),
                            ),
                    )
                    .child(routing_chips),
            );

            form = form.child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(IconName::Bot)
                                    .size_3p5()
                                    .text_color(cx.theme().secondary_foreground),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .font_features(tabular_nums())
                                    .child(format!(
                                        "Available Models ({} of {})",
                                        filtered_catalog.len(),
                                        total_catalog
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("prov-filter-free")
                                    .label(if self.prov_free_only {
                                        "Free Only"
                                    } else {
                                        "All Models"
                                    })
                                    .secondary()
                                    .small()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.prov_free_only = !this.prov_free_only;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("prov-select-free")
                                    .icon(Icon::new(IconName::Check).xsmall())
                                    .label("Select All Free")
                                    .secondary()
                                    .small()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.select_all_free_models(window, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .w(px(180.))
                                    .child(Self::render_input_box(&self.prov_model_search_input, cx)),
                            )
                            .child(
                                secondary_pill_button("prov-fetch-models", "Sync from API")
                                    .icon(Icon::new(IconName::RefreshCw).xsmall())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.fetch_models_for_form(cx);
                                    })),
                            ),
                    ),
            );

            let mut grid_rows = div().v_flex().gap_2p5().w_full();
            for (row_ix, chunk) in filtered_catalog.chunks(3).enumerate() {
                let mut row_el = div().h_flex().w_full().gap_2p5();
                for (col_ix, mid) in chunk.iter().enumerate() {
                    let sel_pos = self.selected_models.iter().position(|m| m == mid);
                    let is_sel = sel_pos.is_some();
                    let is_free = is_free_model(mid);
                    let family = model_family_tag(mid);
                    let mid_click = mid.clone();
                    let sub_status = match sel_pos {
                        Some(0) => "• Primary Active".to_string(),
                        Some(n) => format!("✓ Fallback #{}", n),
                        None => "Click to select".to_string(),
                    };
                    row_el = row_el.child(
                        div()
                            .id(SharedString::from(format!("mcard-{}-{}", row_ix, col_ix)))
                            .flex_1()
                            .min_w_0()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .cursor_pointer()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(if is_sel {
                                cx.theme().input
                            } else {
                                cx.theme().border
                            })
                            .hover(|s| s.bg(cx.theme().list_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.toggle_selected_model(mid_click.clone(), window, cx);
                            }))
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_xs()
                                                    .font_semibold()
                                                    .font_family(cx.theme().mono_font_family.clone())
                                                    .text_color(cx.theme().foreground)
                                                    .child(mid.clone()),
                                            )
                                            .when(is_free, |d| {
                                                d.child(
                                                    div()
                                                        .px_1p5()
                                                        .py(px(1.))
                                                        .rounded_sm()
                                                        .bg(cx.theme().secondary)
                                                        .border_1()
                                                        .border_color(cx.theme().border)
                                                        .text_size(px(9.))
                                                        .font_semibold()
                                                        .text_color(cx.theme().foreground)
                                                        .child("FREE"),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py(px(1.))
                                                    .rounded_sm()
                                                    .bg(cx.theme().secondary)
                                                    .border_1()
                                                    .border_color(cx.theme().border)
                                                    .text_size(px(10.))
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .child(family),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.))
                                                    .text_color(if is_sel {
                                                        cx.theme().foreground
                                                    } else {
                                                        cx.theme().muted_foreground
                                                    })
                                                    .child(sub_status),
                                            ),
                                    ),
                            )
                            .when(is_sel, |d| {
                                d.child(
                                    Icon::new(IconName::Check)
                                        .size_3p5()
                                        .flex_shrink_0()
                                        .text_color(cx.theme().foreground),
                                )
                            }),
                    );
                }
                for _ in chunk.len()..3 {
                    row_el = row_el.child(div().flex_1().min_w_0());
                }
                grid_rows = grid_rows.child(row_el);
            }

            form = form.child(
                div()
                    .w_full()
                    .max_h(px(340.))
                    .overflow_hidden()
                    .child(div().w_full().child(grid_rows).overflow_y_scrollbar()),
            );

            if let Some((ok, msg)) = &self.provider_test_msg {
                form = form.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(if *ok {
                            cx.theme().input
                        } else {
                            cx.theme().danger
                        })
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child(msg.clone()),
                );
            }

            form = form.child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .pt_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("prov-test-conn")
                            .icon(Icon::new(AssetIcon::Wifi).xsmall())
                            .label("Test Connection")
                            .secondary()
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.test_provider_form(cx);
                            })),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("prov-cancel")
                                    .label("Cancel")
                                    .secondary()
                                    .small()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_provider_form = false;
                                        this.editing_provider_id = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("prov-save")
                                    .icon(Icon::new(IconName::Check).xsmall())
                                    .label("Save Provider")
                                    .primary()
                                    .small()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_provider(window, cx);
                                    })),
                            ),
                    ),
            );
            container = container.child(form);
        }

        let cloud_providers: Vec<(usize, &ProviderItem)> = self
            .providers
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.is_cli)
            .collect();
        if cloud_providers.is_empty() {
            container = container.child(
                Self::render_section_card(cx).child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("No API-key providers configured yet. Add an API provider above, or use Connection CLI for subscription accounts."),
                ),
            );
        } else {
            let mut list = div().v_flex().gap_3();
            for (p_idx, item) in cloud_providers {
                let item_for_edit = item.clone();
                let item_for_ping = item.clone();
                let id_toggle = item.id.clone();
                let next_active = !item.active;
                let id_del = item.id.clone();
                let ping_busy = self.prov_ping_busy.as_deref() == Some(item.id.as_str());
                let pool_items = if !item.models.is_empty() {
                    item.models.clone()
                } else if !item.model.is_empty() {
                    vec![item.model.clone()]
                } else {
                    vec!["auto".to_string()]
                };
                let pool_label = format!(
                    "Model Pool ({}): {}",
                    pool_items.len(),
                    pool_items.join(", ")
                );
                let url_text = if item.base_url.is_empty() {
                    "Local-CLI Bridge".to_string()
                } else {
                    item.base_url.clone()
                };

                list = list.child(
                    div()
                        .h_flex()
                        .items_start()
                        .justify_between()
                        .gap_4()
                        .p_4()
                        .rounded_xl()
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .h_flex()
                                .items_start()
                                .gap_3()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .flex_shrink_0()
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "prov-up-{}",
                                                item.id
                                            )))
                                            .icon(Icon::new(IconName::ChevronUp).size_3())
                                            .ghost()
                                            .xsmall()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.move_provider_priority(p_idx, -1, cx);
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "prov-dn-{}",
                                                item.id
                                            )))
                                            .icon(Icon::new(IconName::ChevronDown).size_3())
                                            .ghost()
                                            .xsmall()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.move_provider_priority(p_idx, 1, cx);
                                            })),
                                        ),
                                )
                                .child(
                                    div()
                                        .pt_1()
                                        .flex_shrink_0()
                                        .child(
                                            Switch::new(SharedString::from(format!(
                                                "prov-toggle-{}",
                                                item.id
                                            )))
                                            .checked(item.active)
                                            .on_change(cx.listener(move |this, _, _, cx| {
                                                this.toggle_provider_active(
                                                    id_toggle.clone(),
                                                    next_active,
                                                    cx,
                                                );
                                            })),
                                        ),
                                )
                                .child(
                                    div()
                                        .v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_1p5()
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
                                                        .child(item.name.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .px_2()
                                                        .py(px(1.))
                                                        .rounded_md()
                                                        .bg(cx.theme().background)
                                                        .border_1()
                                                        .border_color(cx.theme().border)
                                                        .text_size(px(11.))
                                                        .text_color(cx.theme().secondary_foreground)
                                                        .child(item.provider_type.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_family(cx.theme().mono_font_family.clone())
                                                .text_color(cx.theme().muted_foreground)
                                                .truncate()
                                                .child(url_text),
                                        )
                                        .child(
                                            div()
                                                .mt_1()
                                                .px_2p5()
                                                .py_2()
                                                .rounded_lg()
                                                .bg(cx.theme().background)
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .font_family(cx.theme().mono_font_family.clone())
                                                .text_size(px(11.))
                                                .text_color(cx.theme().secondary_foreground)
                                                .child(pool_label),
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
                                    Button::new(SharedString::from(format!("prov-ping-{}", item.id)))
                                        .icon(Icon::new(AssetIcon::Wifi).xsmall())
                                        .label(if ping_busy { "Pinging..." } else { "Test Ping" })
                                        .secondary()
                                        .h(px(34.))
                                        .px_4()
                                        .rounded_full()
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().input)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.ping_provider_card(&item_for_ping, cx);
                                        })),
                                )
                                .when(!item.is_cli, |this| {
                                    this.child(
                                        Button::new(SharedString::from(format!("prov-edit-{}", item.id)))
                                            .icon(Icon::new(AssetIcon::SlidersHorizontal).xsmall())
                                            .label("Configure")
                                            .secondary()
                                            .h(px(34.))
                                            .px_4()
                                            .rounded_full()
                                            .bg(cx.theme().background)
                                            .border_1()
                                            .border_color(cx.theme().input)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_edit_provider_form(
                                                    &item_for_edit,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!("prov-del-{}", item.id)))
                                            .icon(Icon::new(AssetIcon::Trash).xsmall())
                                            .ghost()
                                            .w(px(34.))
                                            .h(px(34.))
                                            .rounded_full()
                                            .tooltip("Delete Provider")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.delete_provider(id_del.clone(), cx);
                                            })),
                                    )
                                }),
                        ),
                );
            }
            container = container.child(list);
        }

        container = container.child(
            div()
                .h_flex()
                .items_start()
                .gap_3()
                .p_4()
                .rounded_lg()
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().border)
                .child(
                    Icon::new(IconName::Info)
                        .size_4()
                        .flex_shrink_0()
                        .mt_0p5()
                        .text_color(cx.theme().secondary_foreground),
                )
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
                                .child("Automatic Fallback Routing"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("When executing document tasks, Arunika routes to the primary active model. If an endpoint encounters rate limits or errors, it falls back sequentially to subsequent active providers without interrupting your workflow."),
                        ),
                ),
        );

        container
    }

    fn render_cli_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div().v_flex().gap_4().w_full();

        container = container.child(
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
                                .child(Icon::new(IconName::SquareTerminal).size_4())
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child("Connection CLI & Agent Subscriptions"),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Harness your flat subscription accounts directly with zero per-token fees."),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("cli-ping-bridge")
                                .label("Ping Bridge")
                                .ghost()
                                .h(px(34.))
                                .px_4()
                                .rounded_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_cli_action(
                                        "/api/providers/local-cli/ping",
                                        json!({}),
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            secondary_pill_button(
                                "cli-harvest-all",
                                if self.cli_busy { "Scanning..." } else { "Scan All Agents" },
                            )
                                .icon(Icon::new(IconName::RefreshCw).size_3p5())
                                .rounded_full()
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().input)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_cli_action(
                                        "/api/providers/local-cli/harvest",
                                        json!({}),
                                        cx,
                                    );
                                })),
                        ),
                ),
        );

        let mut list = div().v_flex().gap_3();
        let page_entity = cx.entity().clone();
        for cli in &self.cli_sources {
            let sid = cli.id.clone();
            let sid_refresh_drawer = cli.id.clone();
            let sid_connect = cli.id.clone();
            let sid_radio = cli.id.clone();
            let sid_toggle = cli.id.clone();
            let sid_signout = cli.id.clone();
            let sid_ping = cli.id.clone();
            let sid_open_model = cli.id.clone();
            let sid_load_models = cli.id.clone();
            let docs_url = cli.docs_url.clone();
            let is_expanded = self.expanded_cli.contains(&cli.id);
            let is_ok = cli.connected && !cli.expired;
            let ping_busy = self.cli_ping_busy.as_deref() == Some(cli.id.as_str());
            let models = self
                .cli_model_lists
                .get(&cli.id)
                .cloned()
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| cli.models.clone());
            let selected_model = self
                .cli_selected_models
                .get(&cli.id)
                .cloned()
                .filter(|m| !m.is_empty())
                .or_else(|| models.first().cloned())
                .unwrap_or_else(|| cli.default_model.clone());
            let selected_model_for_connect = selected_model.clone();
            let selected_model_for_radio = selected_model.clone();
            let selected_model_for_ping = selected_model.clone();
            let model_menu_open = self
                .cli_model_menus_open
                .get(&cli.id)
                .copied()
                .unwrap_or(false);
            let windows = self
                .cli_quotas
                .get(&cli.id)
                .cloned()
                .filter(|w| !w.is_empty())
                .unwrap_or_else(|| cli.quota_windows.clone());
            let expiry_label = cli
                .expires_at
                .map(format_expiry_date)
                .unwrap_or_else(|| "—".to_string());
            let status_label = if cli.connected {
                if cli.expired {
                    "Expired"
                } else {
                    "Connected"
                }
            } else {
                "Sign-in needed"
            };
            let mut subtitle_parts = Vec::new();
            subtitle_parts.push(cli.vendor.clone());
            if !cli.account_email.is_empty() {
                subtitle_parts.push(cli.account_email.clone());
            } else if !cli.login_command.is_empty() {
                subtitle_parts.push(cli.login_command.clone());
            }
            if !cli.version.is_empty() {
                subtitle_parts.push(cli.version.clone());
            }
            if !cli.quota_summary.is_empty() {
                subtitle_parts.push(cli.quota_summary.clone());
            }
            let subtitle_text = subtitle_parts.join(" · ");

            let mut card = div()
                .v_flex()
                .flex_shrink_0()
                .rounded_xl()
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden();

            let mut action_left = div().h_flex().items_center().gap_2().flex_wrap();
            if !models.is_empty() {
                let page_for_open = page_entity.clone();
                let page_for_pick = page_entity.clone();
                let models_for_menu = models.clone();
                let selected_for_menu = selected_model.clone();
                let sid_for_pick = sid.clone();
                let trigger_label = format_cli_model_label(&selected_model);
                action_left = action_left.child(
                    Popover::new(SharedString::from(format!("cli-model-pop-{}", cli.id)))
                        .anchor(Anchor::BottomLeft)
                        .p_0()
                        .open(model_menu_open)
                        .on_open_change(move |open, _, cx| {
                            let sid_cb = sid_open_model.clone();
                            let sid_fetch = sid_load_models.clone();
                            page_for_open.update(cx, |p, cx| {
                                let prev = p.cli_model_menus_open.get(&sid_cb).copied().unwrap_or(false);
                                if prev != *open {
                                    p.cli_model_menus_open.insert(sid_cb, *open);
                                    if *open {
                                        p.load_cli_models(sid_fetch, cx);
                                    }
                                    cx.notify();
                                }
                            });
                        })
                        .trigger(
                            Button::new(SharedString::from(format!("cli-model-btn-{}", cli.id)))
                                .icon(Icon::new(AssetIcon::SlidersHorizontal).size_3p5())
                                .label(trigger_label)
                                .dropdown_caret(true)
                                .secondary()
                                .h(px(34.))
                                .px_4()
                                .rounded_full()
                                .border_1()
                                .border_color(cx.theme().input)
                                .bg(cx.theme().background)
                                .text_color(cx.theme().foreground),
                        )
                        .content(move |_, _, cx| {
                            let mut menu = div()
                                .id(SharedString::from(format!("cli-model-list-{}", sid_for_pick)))
                                .v_flex()
                                .min_w(px(240.))
                                .max_h(px(260.))
                                .p_1p5()
                                .gap_1()
                                .rounded_xl()
                                .bg(cx.theme().popover)
                                .border_1()
                                .border_color(cx.theme().border)
                                .overflow_y_scroll();
                            for (m_ix, model_id) in models_for_menu.iter().enumerate() {
                                let is_cur = *model_id == selected_for_menu;
                                let m_val = model_id.clone();
                                let m_label = format_cli_model_label(model_id);
                                let sid_row = sid_for_pick.clone();
                                let page_row = page_for_pick.clone();
                                menu = menu.child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "cli-model-opt-{}-{}",
                                            sid_row, m_ix
                                        )))
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .h(px(32.))
                                        .px_2p5()
                                        .rounded_lg()
                                        .cursor_pointer()
                                        .when(is_cur, |d| d.bg(cx.theme().secondary))
                                        .hover(|d| d.bg(cx.theme().list_hover))
                                        .on_click(move |_, _, cx| {
                                            page_row.update(cx, |p, cx| {
                                                p.cli_selected_models
                                                    .insert(sid_row.clone(), m_val.clone());
                                                p.cli_model_menus_open
                                                    .insert(sid_row.clone(), false);
                                                cx.notify();
                                            });
                                        })
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().foreground)
                                                .truncate()
                                                .child(m_label),
                                        )
                                        .when(is_cur, |d| {
                                            d.child(
                                                Icon::new(IconName::Check)
                                                    .size_3p5()
                                                    .text_color(cx.theme().foreground),
                                            )
                                        }),
                                );
                            }
                            menu
                        }),
                );
            }

            action_left = action_left
                .child(
                    Button::new(SharedString::from(format!("cli-ping-{}", cli.id)))
                        .icon(Icon::new(AssetIcon::Wifi).size_3p5())
                        .label(if ping_busy { "Pinging..." } else { "Test Ping" })
                        .secondary()
                        .h(px(34.))
                        .px_4()
                        .rounded_full()
                        .border_1()
                        .border_color(cx.theme().input)
                        .bg(cx.theme().background)
                        .text_color(cx.theme().foreground)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ping_cli_card(
                                sid_ping.clone(),
                                selected_model_for_ping.clone(),
                                cx,
                            );
                        })),
                )
                .child(
                    Button::new(SharedString::from(format!("cli-docs-{}", cli.id)))
                        .icon(Icon::new(AssetIcon::Globe).size_3p5())
                        .label("Docs")
                        .secondary()
                        .h(px(34.))
                        .px_4()
                        .rounded_full()
                        .border_1()
                        .border_color(cx.theme().input)
                        .bg(cx.theme().background)
                        .text_color(cx.theme().foreground)
                        .on_click(cx.listener(move |_, _, _, cx| {
                            if !docs_url.is_empty() {
                                cx.open_url(&docs_url);
                            }
                        })),
                )
                .child(
                    Button::new(SharedString::from(format!("cli-expand-{}", cli.id)))
                        .icon(if is_expanded {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        })
                        .ghost()
                        .w(px(34.))
                        .h(px(34.))
                        .rounded_full()
                        .tooltip(if is_expanded {
                            "Collapse Details"
                        } else {
                            "Expand Details"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.expanded_cli.contains(&sid_toggle) {
                                this.expanded_cli.remove(&sid_toggle);
                            } else {
                                this.expanded_cli.insert(sid_toggle.clone());
                            }
                            cx.notify();
                        })),
                );

            let connect_btn = if cli.active && is_ok {
                div()
                    .id(SharedString::from(format!("cli-connect-{}", cli.id)))
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .h(px(36.))
                    .px_4()
                    .rounded_full()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(cx.theme().primary)
                    .text_color(cx.theme().primary_foreground)
                    .hover(|d| d.bg(cx.theme().primary_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.activate_cli_source(
                            sid_connect.clone(),
                            selected_model_for_connect.clone(),
                            is_ok,
                            cx,
                        );
                    }))
                    .child(
                        Icon::new(IconName::Check)
                            .size_3p5()
                            .text_color(cx.theme().primary_foreground),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_semibold()
                            .line_height(gpui_kit::relative(1.0))
                            .whitespace_nowrap()
                            .child("Active"),
                    )
            } else if is_ok {
                div()
                    .id(SharedString::from(format!("cli-connect-{}", cli.id)))
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .h(px(36.))
                    .px_4()
                    .rounded_full()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().input)
                    .text_color(cx.theme().foreground)
                    .hover(|d| d.bg(cx.theme().secondary_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.activate_cli_source(
                            sid_connect.clone(),
                            selected_model_for_connect.clone(),
                            is_ok,
                            cx,
                        );
                    }))
                    .child(
                        div()
                            .w(px(6.))
                            .h(px(6.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(cx.theme().success),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_semibold()
                            .line_height(gpui_kit::relative(1.0))
                            .whitespace_nowrap()
                            .child("Use CLI"),
                    )
            } else {
                div()
                    .id(SharedString::from(format!("cli-connect-{}", cli.id)))
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .h(px(36.))
                    .px_4()
                    .rounded_full()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().input)
                    .text_color(cx.theme().foreground)
                    .hover(|d| d.bg(cx.theme().secondary_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.activate_cli_source(
                            sid_connect.clone(),
                            selected_model_for_connect.clone(),
                            is_ok,
                            cx,
                        );
                    }))
                    .child(
                        div()
                            .w(px(6.))
                            .h(px(6.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_semibold()
                            .line_height(gpui_kit::relative(1.0))
                            .whitespace_nowrap()
                            .child("Connect"),
                    )
            };

            card = card.child(
                div()
                    .v_flex()
                    .gap_3p5()
                    .p_4()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_3()
                            .min_w_0()
                            .child(
                                div()
                                    .id(SharedString::from(format!("cli-radio-{}", cli.id)))
                                    .w(px(28.))
                                    .h(px(28.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .bg(if cli.active && is_ok {
                                        cx.theme().foreground
                                    } else {
                                        cx.theme().background
                                    })
                                    .border_1()
                                    .border_color(if cli.active && is_ok {
                                        cx.theme().foreground
                                    } else {
                                        cx.theme().input
                                    })
                                    .hover(|d| d.border_color(cx.theme().foreground))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.activate_cli_source(
                                            sid_radio.clone(),
                                            selected_model_for_radio.clone(),
                                            is_ok,
                                            cx,
                                        );
                                    }))
                                    .child(if cli.active && is_ok {
                                        Icon::new(IconName::Check)
                                            .size_3p5()
                                            .text_color(cx.theme().background)
                                            .into_any_element()
                                    } else {
                                        div()
                                            .w(px(8.))
                                            .h(px(8.))
                                            .rounded_full()
                                            .bg(if is_ok {
                                                cx.theme().success
                                            } else {
                                                cx.theme().muted_foreground
                                            })
                                            .into_any_element()
                                    }),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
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
                                                    .child(cli.display_name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .w(px(6.))
                                                    .h(px(6.))
                                                    .rounded_full()
                                                    .bg(if is_ok {
                                                        cx.theme().success
                                                    } else if cli.expired {
                                                        cx.theme().warning
                                                    } else {
                                                        cx.theme().muted_foreground
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .child(status_label),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .font_features(tabular_nums())
                                            .child(subtitle_text),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(action_left)
                            .child(connect_btn),
                    ),
            );

            if is_expanded {
                let mut drawer = div()
                    .v_flex()
                    .gap_3()
                    .p_4()
                    .bg(cx.theme().background)
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .font_features(tabular_nums())
                            .child(format!("Token expires: {}", expiry_label))
                            .when(!cli.login_command.is_empty(), |d| {
                                d.child(
                                    div()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_size(px(11.))
                                        .child(cli.login_command.clone()),
                                )
                            }),
                    )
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
                                    .child("Rate Limit Windows"),
                            )
                            .child(
                                Button::new(SharedString::from(format!(
                                    "cli-quota-refresh-{}",
                                    cli.id
                                )))
                                .icon(Icon::new(IconName::RefreshCw).size_3p5())
                                .ghost()
                                .w(px(30.))
                                .h(px(30.))
                                .rounded_lg()
                                .tooltip("Refresh Rate Limit Windows")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_cli_quotas(cx);
                                })),
                            ),
                    );

                if windows.is_empty() {
                    drawer = drawer.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(if cli.connected {
                                "No quota windows reported yet. Click refresh to check."
                            } else {
                                "Sign in to view live rate limit windows."
                            }),
                    );
                } else {
                    for w in &windows {
                        let pct = w.remaining.clamp(0.0, 100.0);
                        let fill_pct = pct / 100.0;
                        drawer = drawer.child(
                            div()
                                .v_flex()
                                .gap_1p5()
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
                                        .text_xs()
                                        .font_features(tabular_nums())
                                        .child(
                                            div()
                                                .text_color(cx.theme().secondary_foreground)
                                                .child(w.label.clone()),
                                        )
                                        .child(
                                            div()
                                                .font_semibold()
                                                .text_color(cx.theme().foreground)
                                                .child(format!("{:.0}%", pct)),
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
                                                .w(gpui_kit::relative(fill_pct as f32))
                                                .rounded_full()
                                                .bg(if w.exhausted {
                                                    cx.theme().danger
                                                } else {
                                                    cx.theme().foreground
                                                }),
                                        ),
                                ),
                        );
                    }
                }

                drawer = drawer.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .pt_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(
                            secondary_pill_button(
                                SharedString::from(format!("cli-rtok-{}", cli.id)),
                                "Refresh token",
                            )
                                .icon(Icon::new(IconName::RefreshCw).size_3p5())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.refresh_cli_action(
                                        "/api/providers/local-cli/refresh",
                                        json!({ "source": sid_refresh_drawer.clone() }),
                                        cx,
                                    );
                                })),
                        )
                        .when(cli.connected, |d| {
                            d.child(
                                Button::new(SharedString::from(format!("cli-signout-{}", cli.id)))
                                    .icon(Icon::new(AssetIcon::LogOut).size_3p5())
                                    .label("Sign out")
                                    .ghost()
                                    .h(px(34.))
                                    .px_4()
                                    .rounded_full()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.sign_out_cli(sid_signout.clone(), cx);
                                    })),
                            )
                        }),
                );

                card = card.child(drawer);
            }

            list = list.child(card);
        }
        container.child(list)
    }

    fn render_apps_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .gap_4()
            .w_full()
            .child(
                Self::render_section_card(cx).child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .min_w_0()
                                .child(
                                    div()
                                        .w(px(36.))
                                        .h(px(36.))
                                        .flex_shrink_0()
                                        .rounded_md()
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::new(IconName::LayoutDashboard)
                                                .size_4()
                                                .text_color(cx.theme().secondary_foreground),
                                        ),
                                )
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .min_w_0()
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
                                                        .child("ArunikaZen Business & ERP Integration"),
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
                                                        .text_color(if self.pos_status.connected {
                                                            cx.theme().success
                                                        } else {
                                                            cx.theme().muted_foreground
                                                        })
                                                        .child(if self.pos_status.connected {
                                                            "Active & Linked"
                                                        } else {
                                                            "Standby / Unlinked"
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(if self.pos_status.connected {
                                                    format!(
                                                        "Linked to {} · Operator: {}",
                                                        self.pos_status.store_name,
                                                        if self.pos_status.operator_name.is_empty() {
                                                            "Admin"
                                                        } else {
                                                            &self.pos_status.operator_name
                                                        }
                                                    )
                                                } else {
                                                    "Allow Arunika to query inventory, reconcile invoices, and sync business tables directly with ArunikaZen ERP.".to_string()
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("pos-setup-guide")
                                .icon(Icon::new(IconName::BookOpen).size_3p5())
                                .label("Setup Guide")
                                .secondary()
                                .h(px(34.))
                                .px_4()
                                .rounded_full()
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().input)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pos_guide_step = Some(0);
                                    cx.notify();
                                })),
                        ),
                ),
            )
            .child(
                Self::render_section_card(cx)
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
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child("API Connection & Credentials"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Enter the local IP/port or domain of your ArunikaZen desktop/server instance."),
                                    ),
                            )
                            .child(
                                secondary_pill_button("pos-auto-detect", "Auto-Detect Port")
                                    .icon(Icon::new(IconName::RefreshCw).size_3p5())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.run_pos_action("/api/desktop/pos-detect", window, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_4()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child(Icon::new(AssetIcon::Wifi).size_3())
                                            .child("Host URL / Server Endpoint")
                                            .child(
                                                div()
                                                    .text_color(cx.theme().danger)
                                                    .child("*"),
                                            ),
                                    )
                                    .child(Self::render_input_box(&self.pos_host_input, cx))
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .text_size(px(11.))
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Usually")
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py(px(1.))
                                                    .rounded_sm()
                                                    .bg(cx.theme().background)
                                                    .font_family(cx.theme().mono_font_family.clone())
                                                    .child("http://127.0.0.1:8000"),
                                            )
                                            .child("or your store's LAN IP."),
                                    ),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child(Icon::new(AssetIcon::KeyRound).size_3())
                                            .child("API Key / Access Token"),
                                    )
                                    .child(Self::render_secret_input_box(&self.pos_key_input, cx)),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .gap_4()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .v_flex()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .text_xs()
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .child(Icon::new(AssetIcon::User).size_3())
                                                    .child("Operator Username"),
                                            )
                                            .child(Self::render_input_box(&self.pos_user_input, cx)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .v_flex()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .text_xs()
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .child(Icon::new(AssetIcon::Lock).size_3())
                                                    .child("Operator Password / PIN"),
                                            )
                                            .child(Self::render_secret_input_box(&self.pos_pass_input, cx)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .pt_3()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(
                                Button::new("pos-test")
                                    .icon(Icon::new(AssetIcon::Wifi).size_3p5())
                                    .label("Test Connection")
                                    .secondary()
                                    .h(px(34.))
                                    .px_4()
                                    .rounded_full()
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(cx.theme().input)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.run_pos_action("/api/desktop/pos-test", window, cx);
                                    })),
                            )
                            .child(
                                Button::new("pos-save")
                                    .icon(Icon::new(IconName::Check).size_3p5())
                                    .label("Save Configuration")
                                    .primary()
                                    .h(px(34.))
                                    .px_4()
                                    .rounded_full()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_pos_config(cx);
                                    })),
                            ),
                    ),
            )
    }

    fn render_automation_row(
        &self,
        id: &'static str,
        icon: IconName,
        title: &'static str,
        desc: &'static str,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_4()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().sidebar)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .gap_3()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .w(px(36.))
                            .h(px(36.))
                            .flex_shrink_0()
                            .rounded_md()
                            .bg(if enabled {
                                cx.theme().primary
                            } else {
                                cx.theme().secondary
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(icon)
                                    .size_4()
                                    .text_color(if enabled {
                                        cx.theme().primary_foreground
                                    } else {
                                        cx.theme().secondary_foreground
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(desc),
                            ),
                    ),
            )
            .child(
                div().flex_shrink_0().child(
                    Switch::new(SharedString::from(format!("auto-toggle-{}", id)))
                        .checked(enabled)
                        .on_change(cx.listener(move |this, _, _, cx| {
                            this.toggle_automation_pref(id, cx);
                        })),
                ),
            )
    }

    fn render_automation_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .gap_4()
            .w_full()
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Settings2).size_4())
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child("Desktop Automation & OS Behavior"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Configure desktop Office automation (Word, Excel, PowerPoint), document application interaction, and operating system notifications."),
                    ),
            )
            .child(
                div()
                    .v_flex()
                    .gap_3()
                    .child(self.render_automation_row(
                        "auto_open_office",
                        IconName::LayoutDashboard,
                        "Launch Microsoft Office on Edit",
                        "Opens native desktop Office applications visibly on screen when executing document tasks. If disabled, modifications run silently in headless mode.",
                        self.automation.auto_open_office,
                        cx,
                    ))
                    .child(self.render_automation_row(
                        "auto_backup",
                        IconName::CircleCheck,
                        "Automatic Snapshot Backup Before Modifications",
                        "Creates an immutable local snapshot in .arunika/baseline/ before mutating files for instant recovery.",
                        self.automation.auto_backup,
                        cx,
                    ))
                    .child(self.render_automation_row(
                        "desktop_notification",
                        IconName::Bell,
                        "Desktop OS Notifications",
                        "Displays native desktop notifications when document and ledger tasks complete.",
                        self.automation.desktop_notification,
                        cx,
                    ))
                    .child(self.render_automation_row(
                        "smart_compaction",
                        IconName::Cpu,
                        "Smart Context Compaction & Token Pruning",
                        "Automatically compacts conversation history and prunes old raw tool outputs to reduce token usage without losing working context.",
                        self.automation.smart_compaction,
                        cx,
                    ))
                    .child(
                        Self::render_section_card(cx).child(
                            div()
                                .h_flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("auto-test-notify")
                                        .icon(Icon::new(IconName::Bell).size_3p5())
                                        .label("Test Notification")
                                        .secondary()
                                        .h(px(34.))
                                        .px_4()
                                        .rounded_full()
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().input)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.test_desktop_notification(cx);
                                        })),
                                )
                                .child(
                                    Button::new("auto-backup-ws")
                                        .icon(Icon::new(IconName::Folder).size_3p5())
                                        .label("Backup Workspace")
                                        .secondary()
                                        .h(px(34.))
                                        .px_4()
                                        .rounded_full()
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().input)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.backup_active_workspace(cx);
                                        })),
                                )
                                .child(
                                    secondary_pill_button("auto-check-updates", "Check Updates")
                                        .icon(Icon::new(IconName::RefreshCw).size_3p5())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.check_for_updates(cx);
                                        })),
                                ),
                        ),
                    ),
            )
    }

    fn render_messaging_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div().v_flex().gap_4().w_full();

        container = container.child(
            Self::render_section_card(cx)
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
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child("Enable Telegram Bot Bridge"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(if self.msg_status.telegram_connected {
                                            format!("Connected as @{}", self.msg_status.bot_username)
                                        } else {
                                            "Turn on to let Arunika poll Telegram for incoming chat instructions and send progress updates.".to_string()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .flex_shrink_0()
                                .child(
                                    Button::new("tg-setup-guide")
                                        .icon(Icon::new(IconName::BookOpen).size_3p5())
                                        .label("Setup Guide")
                                        .secondary()
                                        .h(px(34.))
                                        .px_4()
                                        .rounded_full()
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().input)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.tg_guide_step = Some(0);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Switch::new("msg-enable-toggle")
                                        .checked(self.msg_enabled)
                                        .on_change(cx.listener(|this, checked, _, cx| {
                                            this.msg_enabled = *checked;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_3()
                        .child(
                            div()
                                .v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().secondary_foreground)
                                        .child("Telegram Bot Token"),
                                )
                                .child(Self::render_secret_input_box(&self.msg_token_input, cx))
                                .child(
                                    div()
                                        .h_flex()
                                        .pt_1()
                                        .child(
                                            Button::new("msg-test-token")
                                                .icon(Icon::new(IconName::CircleCheck).size_3p5())
                                                .label("Test Bot Token")
                                                .secondary()
                                                .h(px(34.))
                                                .px_4()
                                                .rounded_full()
                                                .bg(cx.theme().background)
                                                .border_1()
                                                .border_color(cx.theme().input)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.test_telegram_token(cx);
                                                })),
                                        ),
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
                                        .child("Allowed Telegram User ID (Whitelist)"),
                                )
                                .child(Self::render_input_box(&self.msg_user_input, cx))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Only messages sent by this Telegram User ID will be executed. All other accounts are rejected."),
                                ),
                        )
                        .child(
                            div()
                                .v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().secondary_foreground)
                                                .child("Target Workspace Folder"),
                                        )
                                        .child(
                                            Button::new("msg-use-current")
                                                .label("Use Active Folder")
                                                .ghost()
                                                .h(px(28.))
                                                .px_3()
                                                .rounded_full()
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    let cur = this.workspace_path.to_string();
                                                    this.msg_folder_input.update(cx, |st, cx| {
                                                        st.set_value(cur, window, cx)
                                                    });
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(Self::render_input_box(&self.msg_folder_input, cx)),
                                        )
                                        .child(
                                            Button::new("msg-browse-folder")
                                                .icon(Icon::new(IconName::FolderOpen).size_3p5())
                                                .label("Browse...")
                                                .secondary()
                                                .h(px(38.))
                                                .px_4()
                                                .rounded_full()
                                                .bg(cx.theme().background)
                                                .border_1()
                                                .border_color(cx.theme().input)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.browse_messaging_folder(window, cx);
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child("All files, spreadsheets, and documents edited via Telegram will be bound strictly to this folder."),
                                ),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_end()
                        .pt_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(
                            Button::new("msg-save")
                                .icon(Icon::new(IconName::Check).size_3p5())
                                .label("Save Configuration")
                                .primary()
                                .h(px(34.))
                                .px_4()
                                .rounded_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_messaging_config(cx);
                                })),
                        ),
                ),
        );

        container = container.child(
            Self::render_section_card(cx).child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child("WhatsApp Sidecar Bridge"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(if self.msg_status.whatsapp_connected {
                                        format!("Linked number: {}", self.msg_status.whatsapp_phone)
                                    } else {
                                        "Disconnected. Enable sidecar pairing from Engine settings."
                                            .to_string()
                                    }),
                            ),
                    )
                    .when(!self.msg_status.whatsapp_connected, |this| {
                        this.child(
                            Button::new("wa-check-qr")
                                .label("Check QR Status")
                                .secondary()
                                .h(px(34.))
                                .px_4()
                                .rounded_full()
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().input)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.check_whatsapp_qr(cx);
                                })),
                        )
                    })
                    .when(self.msg_status.whatsapp_connected, |this| {
                        this.child(
                            Button::new("wa-logout")
                                .label("Disconnect")
                                .danger()
                                .h(px(34.))
                                .px_4()
                                .rounded_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let engine = this.engine.clone();
                                    cx.spawn(async move |this, cx| {
                                        let _ = engine
                                            .dispatch_json(
                                                "POST",
                                                "/api/messaging/whatsapp/logout",
                                                json!({}),
                                            )
                                            .await;
                                        let _ = this.update(cx, |page, cx| {
                                            page.msg_status.whatsapp_connected = false;
                                            page.msg_status.whatsapp_phone.clear();
                                            page.set_banner(true, "WhatsApp disconnected.", cx);
                                        });
                                    })
                                    .detach();
                                })),
                        )
                    }),
            ),
        );

        container
    }

    fn render_account_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div().v_flex().gap_4().w_full();

        container = container.child(
            div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(IconName::CircleUser).size_4())
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("User Account & License"),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Manage your workstation profile, local offline identity, and workstation license."),
                ),
        );

        if let Some(acc) = &self.active_account {
            container = container.child(
                Self::render_section_card(cx).child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .w(px(36.))
                                        .h(px(36.))
                                        .flex_shrink_0()
                                        .rounded_md()
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::new(IconName::CircleUser)
                                                .size_4()
                                                .text_color(cx.theme().foreground),
                                        ),
                                )
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(cx.theme().foreground)
                                                .child(if acc.name.is_empty() {
                                                    acc.email.clone()
                                                } else {
                                                    format!("{} ({})", acc.name, acc.email)
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(format!(
                                                    "License: {} · Native GPUI Workstation (Windows)",
                                                    acc.plan
                                                )),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("acc-signout")
                                .label("Sign Out")
                                .danger()
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sign_out_account(cx);
                                })),
                        ),
                ),
            );
        } else {
            container = container.child(
                Self::render_section_card(cx)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(36.))
                                    .h(px(36.))
                                    .flex_shrink_0()
                                    .rounded_md()
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::ArrowRight)
                                            .size_4()
                                            .text_color(cx.theme().secondary_foreground),
                                    ),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child("Sign In to Arunika"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Configure your local workstation profile and license metadata."),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_3()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child("Display Name"),
                                    )
                                    .child(Self::render_input_box(&self.acc_name_input, cx)),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child("Email Address"),
                                    )
                                    .child(Self::render_input_box(&self.acc_email_input, cx)),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child("License Plan"),
                                    )
                                    .child(Self::render_input_box(&self.acc_plan_input, cx)),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .pt_2()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .id("acc-signin")
                                    .h_flex()
                                    .items_center()
                                    .justify_center()
                                    .gap_2()
                                    .h(px(36.))
                                    .px_5()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .bg(cx.theme().primary)
                                    .text_color(cx.theme().primary_foreground)
                                    .hover(|d| d.bg(cx.theme().primary_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_local_account(cx);
                                    }))
                                    .child(
                                        Icon::new(IconName::ArrowRight)
                                            .size_3p5()
                                            .text_color(cx.theme().primary_foreground),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_semibold()
                                            .line_height(gpui_kit::relative(1.0))
                                            .whitespace_nowrap()
                                            .child("Sign In"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .pt_2()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(Icon::new(IconName::CircleCheck).size_3())
                            .child("Privacy & Offline Guarantee: Arunika operates fully offline in local mode without requiring an active account or internet login."),
                    ),
            );
        }

        if !self.stored_accounts.is_empty() {
            let mut accounts_box = Self::render_section_card(cx).child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child("Synced Engine Accounts"),
            );
            for acc in &self.stored_accounts {
                accounts_box = accounts_box.child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .rounded(px(6.0))
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(acc.email.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(acc.plan.clone()),
                        ),
                );
            }
            container = container.child(accounts_box);
        }

        container
    }

    fn render_pos_guide_modal(&self, step: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let host_url = self.pos_host_input.read(cx).value().trim().to_string();
        let display_host = if host_url.is_empty() {
            "http://127.0.0.1:5000".to_string()
        } else {
            host_url
        };
        let display_host_copy = display_host.clone();
        let step_labels = ["1. Server Host", "2. API Key", "3. Cashier ID", "4. Sync Test"];
        let mut tabs = div()
            .h_flex()
            .items_center()
            .gap_1()
            .p_1()
            .rounded_full()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border);
        for (idx, lbl) in step_labels.iter().enumerate() {
            let active = step == idx;
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("pos-guide-tab-{}", idx)))
                    .flex_1()
                    .min_w_0()
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .h(px(32.))
                    .px_3()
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
                        this.pos_guide_step = Some(idx);
                        cx.notify();
                    }))
                    .child(div().truncate().child(*lbl)),
            );
        }

        let body = match step {
            0 => div()
                .v_flex()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(22.))
                                .h(px(22.))
                                .rounded_full()
                                .bg(cx.theme().secondary)
                                .border_1()
                                .border_color(cx.theme().input)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_semibold()
                                .font_features(tabular_nums())
                                .child("1"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("ArunikaZen Host URL & Port Detection"),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("ArunikaZen runs locally on your machine on port 5000 by default. If multiple services are running, it dynamically falls back between port 5000 and 5100."),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_2()
                        .p_4()
                        .rounded_xl()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().secondary_foreground)
                                        .child("Configured / Detected Host URL:"),
                                )
                                .child(
                                    Button::new("pos-guide-copy-url")
                                        .icon(Icon::new(AssetIcon::Copy).size_3())
                                        .label("Copy")
                                        .ghost()
                                        .h(px(28.))
                                        .px_3()
                                        .rounded_full()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                display_host_copy.clone(),
                                            ));
                                            this.set_banner(true, "Copied Host URL.", cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .bg(cx.theme().sidebar)
                                .border_1()
                                .border_color(cx.theme().border)
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(display_host),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Tip: Click 'Auto-Detect Port' next to the host input anytime to automatically discover your running ArunikaZen server."),
                ),
            1 => div()
                .v_flex()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(22.))
                                .h(px(22.))
                                .rounded_full()
                                .bg(cx.theme().secondary)
                                .border_1()
                                .border_color(cx.theme().input)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_semibold()
                                .font_features(tabular_nums())
                                .child("2"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("Integration API Key (Bearer Token)"),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("Arunika Agent requires an authorized Bearer Token to access atomic sales order execution, stock queries, and drawer audits."),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1p5()
                        .p_4()
                        .rounded_xl()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child("1. Open the ArunikaZen desktop app.")
                        .child("2. Navigate to Settings > Integration & API Key.")
                        .child("3. Click 'Generate Token' or copy the active integration key.")
                        .child("4. Paste the key into the 'API Key / Access Token' field."),
                ),
            2 => div()
                .v_flex()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(22.))
                                .h(px(22.))
                                .rounded_full()
                                .bg(cx.theme().secondary)
                                .border_1()
                                .border_color(cx.theme().input)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_semibold()
                                .font_features(tabular_nums())
                                .child("3"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("Cashier Operator Code & Authentication"),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("Transactions and inventory deductions in ArunikaZen must be tied to a valid cashier identity for regulatory compliance and audit logs."),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_2()
                        .p_4()
                        .rounded_xl()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_xs()
                        .child(
                            div()
                                .text_color(cx.theme().secondary_foreground)
                                .child("Operator Code: Your registered cashier username (e.g., OPERATOR or cashier01). Normal uppercase and lowercase are supported."),
                        )
                        .child(
                            div()
                                .text_color(cx.theme().secondary_foreground)
                                .child("Operator Password: The cashier shift PIN or password used to authorize register operations."),
                        ),
                ),
            _ => div()
                .v_flex()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(22.))
                                .h(px(22.))
                                .rounded_full()
                                .bg(cx.theme().secondary)
                                .border_1()
                                .border_color(cx.theme().input)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_semibold()
                                .font_features(tabular_nums())
                                .child("4"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("Test Connection & Ready to Work"),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("Click 'Test Connection' below the credentials form. Once verified, the Connected Store name and Active Operator badge will light up."),
                )
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_start()
                        .gap_2p5()
                        .p_4()
                        .rounded_xl()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            Icon::new(IconName::CircleCheck)
                                .size_4()
                                .flex_shrink_0()
                                .text_color(cx.theme().foreground),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child("Arunika Agent is now ready to query real-time store stock, check prices, and process sales orders directly from your chat prompt."),
                        ),
                ),
        };

        div()
            .id("pos-guide-scrim")
            .absolute()
            .inset_0()
            .bg(cx.theme().overlay)
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .on_click(cx.listener(|this, _, _, cx| {
                this.pos_guide_step = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("pos-guide-card")
                    .v_flex()
                    .w_full()
                    .max_w(px(620.))
                    .p_6()
                    .gap_5()
                    .rounded_xl()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h_flex()
                            .items_start()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .w(px(36.))
                                            .h(px(36.))
                                            .flex_shrink_0()
                                            .rounded_lg()
                                            .bg(cx.theme().secondary)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(Icon::new(IconName::BookOpen).size_4()),
                                    )
                                    .child(
                                        div()
                                            .v_flex()
                                            .gap(px(2.))
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                                    .child("ArunikaZen Connection Guide"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child("Connect Arunika Agent to your ArunikaZen retail transaction engine"),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("pos-guide-close-x")
                                    .icon(Icon::new(IconName::Close).size_3p5())
                                    .ghost()
                                    .w(px(30.))
                                    .h(px(30.))
                                    .rounded_full()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pos_guide_step = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(tabs)
                    .child(body)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .pt_3()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(
                                Button::new("pos-guide-prev")
                                    .icon(Icon::new(IconName::ChevronLeft).size_3p5())
                                    .label("Previous")
                                    .secondary()
                                    .h(px(34.))
                                    .px_4()
                                    .rounded_full()
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(cx.theme().input)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if step > 0 {
                                            this.pos_guide_step = Some(step - 1);
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .font_features(tabular_nums())
                                    .child(format!("{} / 4", step + 1)),
                            )
                            .child(
                                Button::new("pos-guide-next")
                                    .label(if step >= 3 { "Got it, Close" } else { "Next" })
                                    .primary()
                                    .h(px(34.))
                                    .px_5()
                                    .rounded_full()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if step >= 3 {
                                            this.pos_guide_step = None;
                                        } else {
                                            this.pos_guide_step = Some(step + 1);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }

    fn render_telegram_guide_modal(&self, step: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let step_labels = ["1. Create Bot", "2. Copy Token", "3. Whitelist ID", "4. Ready"];
        let mut tabs = div()
            .h_flex()
            .items_center()
            .gap_1()
            .p_1()
            .rounded_full()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border);
        for (idx, lbl) in step_labels.iter().enumerate() {
            let active = step == idx;
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("tg-guide-tab-{}", idx)))
                    .flex_1()
                    .min_w_0()
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .h(px(32.))
                    .px_3()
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
                        this.tg_guide_step = Some(idx);
                        cx.notify();
                    }))
                    .child(div().truncate().child(*lbl)),
            );
        }

        let body = match step {
            0 => div()
                .v_flex()
                .gap_3()
                .p_4()
                .rounded_xl()
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().border)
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
                                .child("Step 1 of 4"),
                        )
                        .child(
                            Button::new("tg-open-botfather")
                                .icon(Icon::new(AssetIcon::ExternalLink).size_3())
                                .label("Open @BotFather on Telegram")
                                .ghost()
                                .h(px(28.))
                                .px_3()
                                .rounded_full()
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.open_url("https://t.me/BotFather");
                                })),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child("Create a New Bot via @BotFather"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("1. Open Telegram on your phone or desktop and search for @BotFather (or click the link above)."),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("2. Send the command:")
                        .child(
                            Button::new("tg-copy-newbot")
                                .icon(Icon::new(AssetIcon::Copy).size_3())
                                .label("/newbot")
                                .secondary()
                                .h(px(28.))
                                .px_3()
                                .rounded_full()
                                .bg(cx.theme().sidebar)
                                .border_1()
                                .border_color(cx.theme().input)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        "/newbot".to_string(),
                                    ));
                                    this.set_banner(true, "Copied /newbot.", cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("3. Choose a display name (e.g. My Document Assistant) and a username ending in 'bot' (e.g. arunika_work_bot)."),
                ),
            1 => div()
                .v_flex()
                .gap_3()
                .p_4()
                .rounded_xl()
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().border)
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
                                .child("Step 2 of 4"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("API Token"),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child("Copy the HTTP API Token"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("After choosing a username, @BotFather replies with your bot token:"),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1p5()
                        .p_3()
                        .rounded_lg()
                        .bg(cx.theme().sidebar)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("Example message from BotFather:"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Use this token to access the HTTP API:"),
                        )
                        .child(
                            div()
                                .px_2p5()
                                .py_1p5()
                                .rounded_md()
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child("7821938210:AAEtVL2_xPQrstUVwXyZ1234"),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("Copy the entire token string and paste it into the Telegram Bot Token field."),
                ),
            2 => div()
                .v_flex()
                .gap_3()
                .p_4()
                .rounded_xl()
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().border)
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
                                .child("Step 3 of 4"),
                        )
                        .child(
                            Button::new("tg-open-userinfobot")
                                .icon(Icon::new(AssetIcon::ExternalLink).size_3())
                                .label("Open @userinfobot on Telegram")
                                .ghost()
                                .h(px(28.))
                                .px_3()
                                .rounded_full()
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.open_url("https://t.me/userinfobot");
                                })),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child("Whitelist Your Telegram Account (Security)"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("To ensure only you can control Arunika on your PC:"),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1p5()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("1. Open @userinfobot on Telegram (click the link above).")
                        .child("2. Send any message or click /start to receive your numeric User ID (e.g. 123456789).")
                        .child("3. Copy this number and paste it into the Allowed Telegram User ID field."),
                ),
            _ => div()
                .v_flex()
                .gap_3()
                .p_4()
                .rounded_xl()
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().border)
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
                                .child("Final Step"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Ready to Use!"),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child("Save & Start Messaging"),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1p5()
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child("1. Turn the toggle switch ON, then click Save Configuration.")
                        .child("2. Open your new bot on Telegram and send /start.")
                        .child("3. Send any document instruction, for example:"),
                )
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(cx.theme().sidebar)
                        .border_1()
                        .border_color(cx.theme().border)
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child("\"summarize these sales notes into summary.xlsx\""),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child(Icon::new(IconName::Check).size_3p5())
                        .child("Arunika on your PC will process the document and reply back to your phone."),
                ),
        };

        div()
            .id("tg-guide-scrim")
            .absolute()
            .inset_0()
            .bg(cx.theme().overlay)
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .on_click(cx.listener(|this, _, _, cx| {
                this.tg_guide_step = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("tg-guide-card")
                    .v_flex()
                    .w_full()
                    .max_w(px(620.))
                    .p_6()
                    .gap_5()
                    .rounded_xl()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h_flex()
                            .items_start()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .w(px(36.))
                                            .h(px(36.))
                                            .flex_shrink_0()
                                            .rounded_lg()
                                            .bg(cx.theme().secondary)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(Icon::new(IconName::BookOpen).size_4()),
                                    )
                                    .child(popup_header(
                                        "Telegram Bot Setup Guide",
                                        "Connect your Telegram bot in 4 simple steps (takes 2-3 minutes)",
                                        cx,
                                    )),
                            )
                            .child(
                                Button::new("tg-guide-close-x")
                                    .icon(Icon::new(IconName::Close).size_3p5())
                                    .ghost()
                                    .w(px(30.))
                                    .h(px(30.))
                                    .rounded_full()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.tg_guide_step = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(tabs)
                    .child(body)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .pt_3()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(
                                Button::new("tg-guide-prev")
                                    .icon(Icon::new(IconName::ChevronLeft).size_3p5())
                                    .label("Previous")
                                    .secondary()
                                    .h(px(34.))
                                    .px_4()
                                    .rounded_full()
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(cx.theme().input)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if step > 0 {
                                            this.tg_guide_step = Some(step - 1);
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .font_features(tabular_nums())
                                    .child(format!("{} / 4", step + 1)),
                            )
                            .child(
                                Button::new("tg-guide-next")
                                    .label(if step >= 3 { "Done & Close Guide" } else { "Next" })
                                    .primary()
                                    .h(px(34.))
                                    .px_5()
                                    .rounded_full()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if step >= 3 {
                                            this.tg_guide_step = None;
                                        } else {
                                            this.tg_guide_step = Some(step + 1);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
}

fn tab_icon(tab: SettingsTab) -> Icon {
    match tab {
        SettingsTab::Models => Icon::new(IconName::Cpu),
        SettingsTab::Cli => Icon::new(IconName::SquareTerminal),
        SettingsTab::Apps => Icon::new(IconName::LayoutDashboard),
        SettingsTab::Mcp => Icon::new(IconName::Network),
        SettingsTab::Pairing => Icon::new(AssetIcon::Link),
        SettingsTab::Automation => Icon::new(IconName::Settings2),
        SettingsTab::Messaging => Icon::new(AssetIcon::MessageSquare),
        SettingsTab::Account => Icon::new(IconName::CircleUser),
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs_row = div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .p_1p5()
            .rounded_xl()
            .bg(cx.theme().sidebar)
            .border_1()
            .border_color(cx.theme().border)
            .w_full()
            .flex_shrink_0();
        for tab in SettingsTab::all() {
            let is_active = self.active_tab == *tab;
            let target = *tab;
            let icon_color = if is_active {
                cx.theme().foreground
            } else {
                cx.theme().muted_foreground
            };
            tabs_row = tabs_row.child(
                div()
                    .id(SharedString::from(format!("settings-tab-{}", tab.id())))
                    .flex_shrink_0()
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .h(px(34.))
                    .px_3p5()
                    .rounded_full()
                    .cursor_pointer()
                    .text_xs()
                    .when(is_active, |d| {
                        d.bg(cx.theme().secondary)
                            .border_1()
                            .border_color(cx.theme().input)
                            .text_color(cx.theme().foreground)
                            .font_semibold()
                    })
                    .when(!is_active, |d| {
                        d.text_color(cx.theme().secondary_foreground)
                            .hover(|s| {
                                s.bg(cx.theme().list_hover)
                                    .text_color(cx.theme().foreground)
                            })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = target;
                        this.status_banner = None;
                        if target == SettingsTab::Mcp && this.mcp_state == SectionLoadState::Idle {
                            this.load_mcp(cx);
                        }
                        if target == SettingsTab::Pairing
                            && this.pairing_state == SectionLoadState::Idle
                        {
                            this.load_pairing(cx);
                        }
                        cx.notify();
                    }))
                    .child(tab_icon(target).xsmall().flex_shrink_0().text_color(icon_color))
                    .child(div().truncate().child(target.label())),
            );
        }

        let header = div()
            .flex_shrink_0()
            .w_full()
            .px_6()
            .pt_6()
            .pb_4()
            .child(
                div()
                    .v_flex()
                    .w_full()
                    .max_w(px(1020.0))
                    .mx_auto()
                    .gap_4()
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_xl()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child("Workstation System Settings"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(
                                        "Configure model routing, desktop office automation behavior, and user account licensing.",
                                    ),
                            ),
                    )
                    .child(tabs_row)
                    .when_some(
                        match self.active_section_state() {
                            SectionLoadState::Loading => Some((true, SharedString::from("Loading section data..."))),
                            SectionLoadState::Failed(err) => Some((false, SharedString::from(format!("Section failed to load: {}", err)))),
                            _ => None,
                        },
                        |this, (is_loading, msg)| {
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
                                    .border_color(if is_loading {
                                        cx.theme().border
                                    } else {
                                        cx.theme().danger
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .text_color(if is_loading {
                                                cx.theme().muted_foreground
                                            } else {
                                                cx.theme().danger_foreground
                                            })
                                            .child(msg),
                                    ),
                            )
                        },
                    )
                    .when_some(self.status_banner.clone(), |this, (ok, msg)| {
                        this.child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded(px(6.0))
                                .bg(cx.theme().secondary)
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
                                        .text_color(cx.theme().foreground)
                                        .child(msg),
                                )
                                .child(
                                    Button::new("settings-banner-close")
                                        .icon(Icon::new(IconName::Close).xsmall())
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.status_banner = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                    }),
            );

        let body = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .v_flex()
                    .size_full()
                    .min_h_full()
                    .px_6()
                    .pb_6()
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .w_full()
                            .max_w(px(1020.0))
                            .mx_auto()
                            .min_h(px(540.0))
                            .p_6()
                            .rounded_xl()
                            .bg(cx.theme().sidebar)
                            .border_1()
                            .border_color(cx.theme().border)
                            .overflow_hidden()
                            .child(match self.active_tab {
                                SettingsTab::Models => self.render_models_tab(cx).into_any_element(),
                                SettingsTab::Cli => self.render_cli_tab(cx).into_any_element(),
                                SettingsTab::Apps => self.render_apps_tab(cx).into_any_element(),
                                SettingsTab::Mcp => self.render_mcp_tab(cx).into_any_element(),
                                SettingsTab::Pairing => self.render_pairing_tab(cx).into_any_element(),
                                SettingsTab::Automation => self.render_automation_tab(cx).into_any_element(),
                                SettingsTab::Messaging => self.render_messaging_tab(cx).into_any_element(),
                                SettingsTab::Account => self.render_account_tab(cx).into_any_element(),
                            }),
                    )
                    .overflow_y_scrollbar(),
            );

        div()
            .relative()
            .v_flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(cx.theme().background)
            .child(header)
            .child(body)
            .when_some(self.pos_guide_step, |this, step| {
                this.child(self.render_pos_guide_modal(step, cx))
            })
            .when_some(self.tg_guide_step, |this, step| {
                this.child(self.render_telegram_guide_modal(step, cx))
            })
    }
}
