pub mod model;

use crate::assets::{arunika_logo, copy_thin_icon};
use crate::engine_api::api::{CreateSessionOptions, SendPromptOptions};
use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::plot::shape::{Arc as RingArc, ArcData};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::text::TextView;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    Anchor, Animation, AnimationExt as _, App, AppContext as _, Bounds, ClipboardEntry,
    ClipboardItem, Context, ElementId, Entity, EventEmitter, Focusable as _, Hsla, ImageFormat,
    InteractiveElement as _, IntoElement, Keystroke, MouseButton, ObjectFit, ParentElement as _,
    PathPromptOptions, Pixels, Render, RenderOnce, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, StyledImage as _, Subscription,
    Window, canvas,
    div, img, point, prelude::FluentBuilder as _, px, size,
};
use std::f32::consts::TAU;
use model::{
    ChatAttachment, ChatMessageView, ChatRole, ModelChoice, PendingPermissionItem,
    PendingQuestionItem, SlashSuggestion, builtin_slash_commands, detect_at_mention_query,
    detect_slash_query, format_duration_label, image_local_path, load_model_choices_from_settings,
    parse_pending_permissions, parse_pending_questions, parse_ui_messages, merge_slash_commands,
    should_show_scroll_to_bottom, try_eval_arithmetic, apply_inline_arithmetic,
    find_inline_arithmetic,
};
use serde_json::json;

#[derive(Debug, Clone)]
pub enum ChatPanelEvent {
    ActiveSessionChanged(Option<String>),
    OpenSearchSessions,
    ModelChanged(SharedString),
    MessagesUpdated,
    RequestClosePanel,
}

const REASONING_EFFORTS: [&str; 4] = ["low", "medium", "high", "tiered"];
const CTRL_J_INDENT_SPACES: usize = 15;

#[derive(IntoElement)]
struct ModelPickerTrigger {
    id: ElementId,
    label: SharedString,
    tooltip_text: SharedString,
    selected: bool,
    open: bool,
}

impl ModelPickerTrigger {
    fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        tooltip_text: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tooltip_text: tooltip_text.into(),
            selected: false,
            open: false,
        }
    }
}

impl Selectable for ModelPickerTrigger {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }

    fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    fn is_open(&self) -> bool {
        self.open
    }
}

impl RenderOnce for ModelPickerTrigger {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tooltip_text = self.tooltip_text.clone();
        let active = self.open || self.selected;
        div()
            .id(self.id)
            .debug_selector(|| "chat-model-picker".into())
            .h(px(22.))
            .px_2()
            .h_flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .max_w_full()
            .flex_shrink(1.0)
            .overflow_hidden()
            .rounded_full()
            .bg(if active {
                cx.theme().list_active
            } else {
                cx.theme().secondary
            })
            .border_1()
            .border_color(cx.theme().border)
            .hover(|s| s.bg(cx.theme().list_hover))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tooltip_text.clone()).build(window, cx))
            .child(
                div()
                    .min_w_0()
                    .flex_shrink(1.0)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_xs()
                    .text_color(cx.theme().secondary_foreground)
                    .child(self.label),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .size_3()
                    .flex_shrink_0()
                    .text_color(cx.theme().muted_foreground),
            )
    }
}

#[derive(IntoElement)]
struct ContextRingTrigger {
    id: ElementId,
    used: u64,
    limit: u64,
    pct: u64,
    tooltip_text: SharedString,
    selected: bool,
    open: bool,
}

impl ContextRingTrigger {
    fn new(
        id: impl Into<ElementId>,
        used: u64,
        limit: u64,
        pct: u64,
        tooltip_text: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            used,
            limit,
            pct,
            tooltip_text: tooltip_text.into(),
            selected: false,
            open: false,
        }
    }
}

impl Selectable for ContextRingTrigger {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }

    fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    fn is_open(&self) -> bool {
        self.open
    }
}

impl RenderOnce for ContextRingTrigger {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tooltip_text = self.tooltip_text.clone();
        let active = self.open || self.selected;
        let used = self.used;
        let limit = self.limit.max(1);
        let pct = self.pct;
        let track_color = cx.theme().muted_foreground.opacity(0.45);
        let fill_color = if pct >= 90 {
            cx.theme().danger
        } else if pct >= 75 {
            cx.theme().primary
        } else {
            cx.theme().foreground
        };

        div()
            .id(self.id)
            .debug_selector(|| "chat-context-btn".into())
            .w(px(22.))
            .h(px(22.))
            .flex_shrink_0()
            .h_flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(active, |d| d.bg(cx.theme().list_active))
            .hover(|s| s.bg(cx.theme().list_hover))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tooltip_text.clone()).build(window, cx))
            .child(
                canvas(
                    move |bounds: Bounds<Pixels>, _, _| bounds,
                    move |_, bounds, window, _| {
                        let size = bounds.size.width.min(bounds.size.height).as_f32();
                        let mid_r = (size * 0.5) - 2.0;
                        let track_half = 0.7f32;
                        let fill_half = 1.65f32;
                        let base_arc = RingArc::new()
                            .inner_radius((mid_r - track_half).max(1.0))
                            .outer_radius(mid_r + track_half);
                        base_arc.paint(
                            &ArcData::new(&(), 0, 100., 0., TAU),
                            track_color,
                            &bounds,
                            window,
                        );
                        if used > 0 {
                            let frac = (used as f32 / limit as f32).clamp(0.08, 1.0);
                            let active_arc = RingArc::new()
                                .inner_radius((mid_r - fill_half).max(0.5))
                                .outer_radius(mid_r + fill_half);
                            active_arc.paint(
                                &ArcData::new(&(), 1, frac * 100., 0., frac * TAU),
                                fill_color,
                                &bounds,
                                window,
                            );
                        }
                    },
                )
                .w(px(16.))
                .h(px(16.)),
            )
    }
}

const DOT_RING_ARMS: usize = 2;
const DOT_RING_DOTS_PER_ARM: usize = 9;
const DOT_RING_SWEEP: f32 = 4.2;

fn dot_ring_dots(delta: f32) -> Vec<(f32, f32, f32)> {
    let spin = delta.clamp(0.0, 1.0) * TAU;
    let mut dots = Vec::with_capacity(DOT_RING_ARMS * DOT_RING_DOTS_PER_ARM);
    for arm in 0..DOT_RING_ARMS {
        let base = spin + arm as f32 * std::f32::consts::PI;
        for i in 0..DOT_RING_DOTS_PER_ARM {
            let t = i as f32 / (DOT_RING_DOTS_PER_ARM - 1) as f32;
            let angle = base + t * DOT_RING_SWEEP;
            let orbit = 0.46 + t * 0.22;
            let radius = 0.055 + t.powf(1.45) * 0.165;
            dots.push((angle.cos() * orbit, angle.sin() * orbit, radius));
        }
    }
    dots
}

#[derive(IntoElement)]
struct DotRingLoader {
    id: ElementId,
    color: Hsla,
    box_size: f32,
}

impl DotRingLoader {
    fn new(id: impl Into<ElementId>, color: Hsla, box_size: f32) -> Self {
        Self {
            id: id.into(),
            color,
            box_size,
        }
    }
}

impl RenderOnce for DotRingLoader {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let color = self.color;
        let box_size = self.box_size;
        div()
            .w(px(box_size))
            .h(px(box_size))
            .flex_shrink_0()
            .with_animation(
                self.id,
                Animation::new(std::time::Duration::from_millis(1500)).repeat(),
                move |this, delta| {
                    let dots = dot_ring_dots(delta);
                    this.child(
                        canvas(
                            move |bounds: Bounds<Pixels>, _, _| bounds,
                            move |_, bounds, window, _| {
                                let half = bounds.size.width.min(bounds.size.height).as_f32() * 0.5;
                                let center_x = bounds.origin.x.as_f32() + bounds.size.width.as_f32() * 0.5;
                                let center_y = bounds.origin.y.as_f32() + bounds.size.height.as_f32() * 0.5;
                                for (dx, dy, dr) in dots.iter().copied() {
                                    let radius = (dr * half).max(0.35);
                                    let cx = center_x + dx * half;
                                    let cy = center_y + dy * half;
                                    let dot_bounds = Bounds::new(
                                        point(px(cx - radius), px(cy - radius)),
                                        size(px(radius * 2.0), px(radius * 2.0)),
                                    );
                                    RingArc::new()
                                        .inner_radius(0.0)
                                        .outer_radius(radius)
                                        .paint(
                                            &ArcData::new(&(), 0, 100., 0., TAU),
                                            color,
                                            &dot_bounds,
                                            window,
                                        );
                                }
                            },
                        )
                        .w(px(box_size))
                        .h(px(box_size)),
                    )
                },
            )
    }
}

fn shimmer_char_color(base: Hsla, shine: Hsla, pos: f32, delta: f32) -> Hsla {
    let center = -0.35 + delta * 1.7;
    let dist = (pos - center).abs();
    let raw = (1.0 - dist / 0.28).clamp(0.0, 1.0);
    let k = raw * raw * (3.0 - 2.0 * raw);
    Hsla {
        h: base.h + (shine.h - base.h) * k,
        s: base.s + (shine.s - base.s) * k,
        l: base.l + (shine.l - base.l) * k,
        a: base.a + (shine.a - base.a) * k,
    }
}

#[derive(IntoElement)]
struct ShimmerText {
    id: ElementId,
    text: SharedString,
    base_color: Hsla,
    shine_color: Hsla,
}

impl ShimmerText {
    fn new(id: impl Into<ElementId>, text: SharedString, base_color: Hsla, shine_color: Hsla) -> Self {
        Self {
            id: id.into(),
            text,
            base_color,
            shine_color,
        }
    }
}

impl RenderOnce for ShimmerText {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let chars: Vec<char> = self.text.chars().collect();
        let len = chars.len().max(1);
        let base = self.base_color;
        let shine = self.shine_color;
        div()
            .h_flex()
            .items_center()
            .flex_shrink_0()
            .with_animation(
                self.id,
                Animation::new(std::time::Duration::from_millis(1600)).repeat(),
                move |this, delta| {
                    this.children(chars.iter().enumerate().map(|(i, ch)| {
                        let pos = if len <= 1 {
                            0.5
                        } else {
                            i as f32 / (len - 1) as f32
                        };
                        let color = shimmer_char_color(base, shine, pos, delta);
                        let mut s = String::with_capacity(ch.len_utf8().max(2));
                        s.push(if *ch == ' ' { '\u{00A0}' } else { *ch });
                        div().text_color(color).child(s)
                    }))
                },
            )
    }
}

pub struct ChatPanel {
    engine: EngineBridge,
    workspace_root: Option<String>,
    active_session_id: Option<String>,
    active_title: SharedString,
    editing_title: bool,
    rename_input: Entity<InputState>,
    messages: Vec<ChatMessageView>,
    hovered_msg_id: Option<String>,
    questions: Vec<PendingQuestionItem>,
    permissions: Vec<PendingPermissionItem>,
    queued_prompts: Vec<String>,
    model_choices: Vec<ModelChoice>,
    cached_default_model: serde_json::Value,
    model_index: usize,
    model_menu_open: bool,
    effort_index: usize,
    show_thinking: bool,
    calc_enabled: bool,
    expanded_work_groups: std::collections::HashSet<String>,
    expanded_steps: std::collections::HashSet<String>,
    is_streaming: bool,
    stream_started_at: Option<std::time::Instant>,
    stream_elapsed_secs: u64,
    stream_status_label: SharedString,
    stream_ticker_gen: u64,
    is_compacting: bool,
    context_tokens: u64,
    context_instructions_tokens: u64,
    context_tools_tokens: u64,
    context_conversation_tokens: u64,
    context_menu_open: bool,
    todo_summary: Option<SharedString>,
    workspace_files: Vec<String>,
    slash_commands: Vec<SlashSuggestion>,
    attached_files: Vec<(String, String)>,
    preview_image: Option<(SharedString, std::path::PathBuf)>,
    composer: Entity<TextareaState>,
    mention_query: Option<String>,
    slash_query: Option<String>,
    popup_selected_index: usize,
    popup_scroll: ScrollHandle,
    messages_scroll: ScrollHandle,
    show_scroll_bottom: bool,
    pending_scroll_bottom: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ChatPanelEvent> for ChatPanel {}

impl ChatPanel {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(rust_i18n::t!("chat.placeholder").to_string())
                .submit_on_enter(true)
                .auto_grow(1, 6)
        });
        let sub = cx.subscribe_in(&composer, window, |this, state, event, window, cx| match event {
            InputEvent::Change => {
                let txt = state.read(cx).value().to_string();
                let next_mention = detect_at_mention_query(&txt);
                let next_slash = detect_slash_query(&txt);
                if next_mention != this.mention_query || next_slash != this.slash_query {
                    this.popup_selected_index = 0;
                    this.popup_scroll.scroll_to_item(0);
                }
                this.mention_query = next_mention;
                this.slash_query = next_slash;
                cx.notify();
            }
            InputEvent::PressEnter { shift: false, .. } => {
                this.send_current_prompt(window, cx);
            }
            _ => {}
        });

        let rename_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("history.rename_placeholder").to_string())
        });
        let rename_sub = cx.subscribe(&rename_input, |this, _, event, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.commit_rename(cx);
            }
        });

        let ctrl_j_composer = composer.clone();
        let ctrl_j_sub = cx.intercept_keystrokes(move |event, window, cx| {
            let ks = &event.keystroke;
            if !ks.key.eq_ignore_ascii_case("j")
                || !ks.modifiers.control
                || ks.modifiers.alt
                || ks.modifiers.shift
                || ks.modifiers.platform
            {
                return;
            }
            if !ctrl_j_composer
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
            {
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            let spaces = " ".repeat(CTRL_J_INDENT_SPACES);
            ctrl_j_composer.update(cx, |state, cx| {
                state.replace(spaces, window, cx);
            });
        });

        let popup_composer = composer.clone();
        let popup_panel = cx.entity().downgrade();
        let popup_key_sub = cx.intercept_keystrokes(move |event, window, cx| {
            let ks = &event.keystroke;
            if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
                return;
            }
            if !popup_composer
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
            {
                return;
            }
            let handled = popup_panel
                .update(cx, |panel, cx| panel.handle_popup_keystroke(ks, window, cx))
                .unwrap_or(false);
            if handled {
                window.prevent_default();
                cx.stop_propagation();
            }
        });

        let mut panel = Self {
            engine,
            workspace_root: workspace_root.clone(),
            active_session_id: None,
            active_title: rust_i18n::t!("chat.new_chat").to_string().into(),
            editing_title: false,
            rename_input,
            messages: Vec::new(),
            hovered_msg_id: None,
            questions: Vec::new(),
            permissions: Vec::new(),
            queued_prompts: Vec::new(),
            model_choices: Vec::new(),
            cached_default_model: json!({ "providerID": "default", "id": "auto" }),
            model_index: 0,
            model_menu_open: false,
            effort_index: 1,
            show_thinking: true,
            calc_enabled: true,
            expanded_work_groups: std::collections::HashSet::new(),
            expanded_steps: std::collections::HashSet::new(),
            is_streaming: false,
            stream_started_at: None,
            stream_elapsed_secs: 0,
            stream_status_label: rust_i18n::t!("chat.thinking_ellipsis").to_string().into(),
            stream_ticker_gen: 0,
            is_compacting: false,
            context_tokens: 0,
            context_instructions_tokens: 0,
            context_tools_tokens: 0,
            context_conversation_tokens: 0,
            context_menu_open: false,
            todo_summary: None,
            workspace_files: Vec::new(),
            slash_commands: builtin_slash_commands(true, true),
            attached_files: Vec::new(),
            preview_image: None,
            composer,
            mention_query: None,
            slash_query: None,
            popup_selected_index: 0,
            popup_scroll: ScrollHandle::new(),
            messages_scroll: ScrollHandle::new(),
            show_scroll_bottom: false,
            pending_scroll_bottom: false,
            _subscriptions: vec![sub, rename_sub, ctrl_j_sub, popup_key_sub],
        };
        panel.refresh_models(cx);
        panel.bootstrap_workspace_data(cx);
        panel
    }

    pub fn active_session_id(&self) -> Option<&str> {
        self.active_session_id.as_deref()
    }

    fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_session_id.is_none() {
            return;
        }
        let current = self.active_title.to_string();
        self.editing_title = true;
        self.rename_input.update(cx, |input, cx| {
            input.set_value(current, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        if self.editing_title {
            self.editing_title = false;
            cx.notify();
        }
    }

    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let next_title = self.rename_input.read(cx).value().trim().to_string();
        self.editing_title = false;
        if next_title.is_empty() {
            cx.notify();
            return;
        }
        let Some(sid) = self.active_session_id.clone() else {
            cx.notify();
            return;
        };
        let prev_title = self.active_title.clone();
        self.active_title = next_title.clone().into();
        cx.notify();
        let eng = self.engine.clone();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().rename_session(&sid, &next_title));
        cx.spawn(async move |this, cx| {
            let res = rx.await;
            if !matches!(res, Ok(Some(_))) {
                let _ = this.update(cx, |panel, cx| {
                    panel.active_title = prev_title;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn undo_user_message(
        &mut self,
        msg_id: String,
        content: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if msg_id.trim().is_empty() {
            return;
        }
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let Some(idx) = self.messages.iter().position(|m| m.id == msg_id) else {
            return;
        };
        let prev_messages = self.messages.clone();
        self.messages.truncate(idx);
        self.hovered_msg_id = None;
        self.mention_query = None;
        self.slash_query = None;
        self.popup_selected_index = 0;
        self.composer.update(cx, |input, cx| {
            input.set_value(content.to_string(), window, cx);
            input.focus(window, cx);
        });
        cx.emit(ChatPanelEvent::MessagesUpdated);
        cx.notify();
        let eng = self.engine.clone();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().revert_session(&sid, &msg_id));
        cx.spawn(async move |this, cx| {
            let res = rx.await;
            if !matches!(res, Ok(Some(_))) {
                let _ = this.update(cx, |panel, cx| {
                    panel.messages = prev_messages;
                    cx.emit(ChatPanelEvent::MessagesUpdated);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn delete_user_message(&mut self, msg_id: String, cx: &mut Context<Self>) {
        if msg_id.trim().is_empty() {
            return;
        }
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let prev_messages = self.messages.clone();
        let before = self.messages.len();
        self.messages.retain(|m| m.id != msg_id);
        if self.messages.len() == before {
            return;
        }
        self.hovered_msg_id = None;
        cx.emit(ChatPanelEvent::MessagesUpdated);
        cx.notify();
        let eng = self.engine.clone();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().delete_message(&sid, &msg_id));
        cx.spawn(async move |this, cx| {
            let res = rx.await;
            if !matches!(res, Ok(Some(_))) {
                let _ = this.update(cx, |panel, cx| {
                    panel.messages = prev_messages;
                    cx.emit(ChatPanelEvent::MessagesUpdated);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    #[cfg(test)]
    pub fn composer_entity(&self) -> Entity<TextareaState> {
        self.composer.clone()
    }

    #[cfg(test)]
    pub fn attached_files(&self) -> &[(String, String)] {
        &self.attached_files
    }

    fn handle_paste_item(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        let mut handled = false;
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(img) => {
                    handled = true;
                    let ext = image_format_ext(img.format());
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    let name = format!("pasted-image-{}.{}", self.attached_files.len() + 1, ext);
                    let file_name = format!("pasted-{}.{}", stamp, ext);
                    let bytes = img.bytes().to_vec();
                    let rx = self.engine.spawn_blocking(move || {
                        let dir = std::env::temp_dir().join("arunika-pasted");
                        let _ = std::fs::create_dir_all(&dir);
                        let path = dir.join(file_name);
                        let _ = std::fs::write(&path, bytes);
                        path.to_string_lossy().to_string()
                    });
                    let name_bg = name.clone();
                    cx.spawn(async move |this, cx| {
                        if let Ok(path) = rx.await {
                            _ = this.update(cx, |panel, cx| {
                                if !panel.attached_files.iter().any(|(_, u)| u == &path) {
                                    panel.attached_files.push((name_bg, path));
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                }
                ClipboardEntry::ExternalPaths(paths) => {
                    for p in paths.paths() {
                        handled = true;
                        let full = p.to_string_lossy().to_string();
                        let name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string();
                        if !self.attached_files.iter().any(|(_, u)| u == &full) {
                            self.attached_files.push((name, full));
                        }
                    }
                    cx.notify();
                }
                _ => {}
            }
        }
        handled
    }

    fn remove_attachment(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.attached_files.len() {
            self.attached_files.remove(idx);
            cx.notify();
        }
    }

    pub fn refresh_models(&mut self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let rx = self.engine.spawn_blocking(move || {
            let settings = eng.engine().read_settings();
            let default_model = eng.engine().default_model_ref();
            let choices = load_model_choices_from_settings(&settings, &default_model);
            (choices, default_model)
        });
        cx.spawn(async move |this, cx| {
            if let Ok((choices, default_model)) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    panel.model_choices = choices;
                    panel.cached_default_model = default_model.clone();
                    let def_pid = default_model
                        .get("providerID")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let def_mid = default_model
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if let Some(pos) = panel
                        .model_choices
                        .iter()
                        .position(|c| c.provider_id == def_pid && c.id == def_mid)
                    {
                        panel.model_index = pos;
                    } else if panel.model_index >= panel.model_choices.len() {
                        panel.model_index = 0;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn set_workspace(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        if self.workspace_root == root {
            return;
        }
        self.workspace_root = root;
        self.active_session_id = None;
        self.messages.clear();
        self.bootstrap_workspace_data(cx);
    }

    pub fn select_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        self.active_session_id = Some(session_id.clone());
        self.refresh_session_view(cx);
        cx.emit(ChatPanelEvent::ActiveSessionChanged(Some(session_id)));
    }

    pub fn create_new_chat(&mut self, cx: &mut Context<Self>) {
        let model = self.selected_model_json();
        let ws = self.workspace_root.clone();
        let eng = self.engine.clone();
        let rx = self.engine.spawn_blocking(move || {
            eng.engine().create_session(CreateSessionOptions {
                directory: ws,
                title: Some("New Chat".to_string()),
                model: Some(model),
                ..Default::default()
            })
        });
        cx.spawn(async move |this, cx| {
            if let Ok(sess) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    let sid = sess.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
                    panel.active_session_id = sid.clone();
                    panel.active_title = rust_i18n::t!("chat.new_chat").to_string().into();
                    panel.messages.clear();
                    panel.refresh_session_view(cx);
                    cx.emit(ChatPanelEvent::ActiveSessionChanged(sid));
                });
            }
        })
        .detach();
    }

    fn start_stream_timer(&mut self, label: SharedString, cx: &mut Context<Self>) {
        self.stream_status_label = label;
        if self.stream_started_at.is_some() {
            return;
        }
        let started = std::time::Instant::now();
        self.stream_started_at = Some(started);
        self.stream_elapsed_secs = 0;
        self.stream_ticker_gen = self.stream_ticker_gen.wrapping_add(1);
        let gen = self.stream_ticker_gen;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let keep_going = this
                    .update(cx, |panel, cx| {
                        if !panel.is_streaming || panel.stream_ticker_gen != gen {
                            return false;
                        }
                        panel.stream_elapsed_secs = started.elapsed().as_secs();
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn stop_stream_timer(&mut self) {
        self.stream_ticker_gen = self.stream_ticker_gen.wrapping_add(1);
        self.stream_started_at = None;
        self.stream_elapsed_secs = 0;
    }

    fn scroll_messages_to_bottom(&mut self, cx: &mut Context<Self>) {
        let max_y = f32::from(self.messages_scroll.max_offset().y).max(0.0);
        self.messages_scroll.set_offset(point(px(0.), px(-max_y)));
        self.show_scroll_bottom = false;
        cx.notify();
    }

    fn sync_thinking_slash_label(&mut self) {
        let desc: SharedString = if self.show_thinking {
            rust_i18n::t!("chat.collapse_thinking").to_string().into()
        } else {
            rust_i18n::t!("chat.expand_thinking").to_string().into()
        };
        if let Some(cmd) = self
            .slash_commands
            .iter_mut()
            .find(|c| c.name.eq_ignore_ascii_case("thinking"))
        {
            cmd.description = desc;
        }
    }

    fn sync_calc_slash_label(&mut self) {
        let desc: SharedString = if self.calc_enabled {
            rust_i18n::t!("chat.slash.calc_disable").to_string().into()
        } else {
            rust_i18n::t!("chat.slash.calc_enable").to_string().into()
        };
        if let Some(cmd) = self
            .slash_commands
            .iter_mut()
            .find(|c| c.name.eq_ignore_ascii_case("calc"))
        {
            cmd.description = desc;
        }
    }

    fn execute_slash_command(
        &mut self,
        raw_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let name = raw_name.trim().trim_start_matches('/').to_ascii_lowercase();
        match name.as_str() {
            "thinking" => {
                self.show_thinking = !self.show_thinking;
                self.sync_thinking_slash_label();
                self.composer.update(cx, |c, cx| c.set_value("", window, cx));
                self.mention_query = None;
                self.slash_query = None;
                cx.notify();
                true
            }
            "calc" => {
                self.calc_enabled = !self.calc_enabled;
                self.sync_calc_slash_label();
                let status_key = if self.calc_enabled {
                    "chat.slash.calc_status_on"
                } else {
                    "chat.slash.calc_status_off"
                };
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let notice_id = format!("calc-toggle-{}", stamp);
                self.messages.push(ChatMessageView {
                    id: notice_id.clone(),
                    role: ChatRole::Assistant,
                    content: rust_i18n::t!(status_key).to_string().into(),
                    reasoning: None,
                    steps: Vec::new(),
                    files: Vec::new(),
                    time_label: None,
                    duration_ms: None,
                });
                self.composer.update(cx, |c, cx| c.set_value("", window, cx));
                self.mention_query = None;
                self.slash_query = None;
                self.pending_scroll_bottom = true;
                self.show_scroll_bottom = false;
                cx.notify();
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(3))
                        .await;
                    let _ = this.update(cx, |panel, cx| {
                        let before = panel.messages.len();
                        panel.messages.retain(|m| m.id != notice_id);
                        if panel.messages.len() != before {
                            cx.notify();
                        }
                    });
                })
                .detach();
                true
            }
            "compact" => {
                self.composer.update(cx, |c, cx| c.set_value("", window, cx));
                self.mention_query = None;
                self.slash_query = None;
                self.compact_session(cx);
                true
            }
            "grill-me" => {
                self.composer.update(cx, |c, cx| {
                    c.set_value(
                        "Interview me deeply about requirements before executing: ",
                        window,
                        cx,
                    );
                    c.focus(window, cx);
                });
                self.mention_query = None;
                self.slash_query = None;
                cx.notify();
                true
            }
            "new" => {
                self.composer.update(cx, |c, cx| c.set_value("", window, cx));
                self.mention_query = None;
                self.slash_query = None;
                self.create_new_chat(cx);
                true
            }
            "search-section" => {
                self.composer.update(cx, |c, cx| c.set_value("", window, cx));
                self.mention_query = None;
                self.slash_query = None;
                cx.emit(ChatPanelEvent::OpenSearchSessions);
                cx.notify();
                true
            }
            "clear" => {
                self.composer.update(cx, |c, cx| c.set_value("", window, cx));
                self.mention_query = None;
                self.slash_query = None;
                self.messages.clear();
                self.create_new_chat(cx);
                true
            }
            _ => false,
        }
    }

    pub fn handle_engine_event(&mut self, evt_type: &str, cx: &mut Context<Self>) {
        self.handle_engine_event_payload(evt_type, &serde_json::Value::Null, cx);
    }

    pub fn handle_engine_event_payload(
        &mut self,
        evt_type: &str,
        props: &serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        let evt_sid = props
            .get("sessionID")
            .or_else(|| props.get("sessionId"))
            .and_then(|v| v.as_str());
        if let (Some(active), Some(sid)) = (self.active_session_id.as_deref(), evt_sid) {
            if active != sid {
                return;
            }
        }
        match evt_type {
            "session.updated" => {
                if let Some(title) = props.get("title").and_then(|v| v.as_str()) {
                    let trimmed = title.trim();
                    if !trimmed.is_empty() {
                        self.active_title = trimmed.to_string().into();
                        cx.notify();
                    }
                }
            }
            "session.message.deleted" => {
                if let Some(mid) = props.get("messageID").and_then(|v| v.as_str()) {
                    let before = self.messages.len();
                    self.messages.retain(|m| m.id != mid);
                    if self.messages.len() != before {
                        cx.emit(ChatPanelEvent::MessagesUpdated);
                        cx.notify();
                    }
                }
            }
            "session.next.text.delta" => {
                if let Some(delta) = props.get("delta").and_then(|v| v.as_str()) {
                    if !delta.is_empty() {
                        self.is_streaming = true;
                        self.start_stream_timer(rust_i18n::t!("chat.thinking_ellipsis").to_string().into(), cx);
                        apply_streaming_delta(&mut self.messages, delta, false);
                        cx.notify();
                    }
                }
            }
            "session.next.reasoning.delta" => {
                if let Some(delta) = props.get("delta").and_then(|v| v.as_str()) {
                    if !delta.is_empty() {
                        self.is_streaming = true;
                        self.start_stream_timer(rust_i18n::t!("chat.thinking_ellipsis").to_string().into(), cx);
                        apply_streaming_delta(&mut self.messages, delta, true);
                        cx.notify();
                    }
                }
            }
            "session.next.step.started" => {
                self.is_streaming = true;
                self.start_stream_timer(rust_i18n::t!("chat.working_ellipsis").to_string().into(), cx);
                cx.notify();
            }
            "session.next.text.started" | "session.next.reasoning.started" => {
                self.is_streaming = true;
                self.start_stream_timer(rust_i18n::t!("chat.thinking_ellipsis").to_string().into(), cx);
                cx.notify();
            }
            "session.next.text.ended"
            | "session.next.reasoning.ended"
            | "session.next.step.ended" => {}
            _ if evt_type.starts_with("message.")
                || evt_type.starts_with("session.")
                || evt_type.starts_with("question.")
                || evt_type.starts_with("permission.") =>
            {
                self.refresh_session_view(cx);
            }
            _ => {}
        }
    }

    fn bootstrap_workspace_data(&mut self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let ws = self.workspace_root.clone();
        let rx = self.engine.spawn_bg(async move {
            let sessions = eng.engine().list_sessions(ws.as_deref(), 20);
            let files = ws
                .as_deref()
                .map(|r| eng.engine().find_files(std::path::Path::new(r), "", 120))
                .unwrap_or_default();
            let cmds = eng
                .engine()
                .list_commands(ws.as_deref().unwrap_or(""))
                .await
                .into_iter()
                .map(|c| SlashSuggestion {
                    name: c.name,
                    description: c.description.unwrap_or_default().into(),
                })
                .collect::<Vec<_>>();
            (sessions, files, cmds)
        });

        cx.spawn(async move |this, cx| {
            if let Ok((sessions, files, cmds)) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    panel.workspace_files = files;
                    panel.slash_commands = merge_slash_commands(
                        panel.show_thinking,
                        panel.calc_enabled,
                        cmds,
                    );
                    if panel.active_session_id.is_none() {
                        if let Some(first) = sessions.first() {
                            panel.active_session_id =
                                first.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
                        }
                    }
                    panel.refresh_session_view(cx);
                    cx.emit(ChatPanelEvent::ActiveSessionChanged(
                        panel.active_session_id.clone(),
                    ));
                });
            }
        })
        .detach();
    }

    pub fn refresh_session_view(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.active_session_id.clone() else {
            self.is_streaming = false;
            self.stop_stream_timer();
            self.context_tokens = 0;
            self.context_instructions_tokens = 0;
            self.context_tools_tokens = 0;
            self.context_conversation_tokens = 0;
            self.todo_summary = None;
            self.questions.clear();
            self.permissions.clear();
            cx.notify();
            return;
        };
        let eng = self.engine.clone();
        let sid_ctx = sid.clone();
        let rx = self.engine.spawn_blocking(move || {
            let session = eng.engine().get_session(&sid);
            let page = eng.engine().list_session_messages(&sid, true, false, 0, 100);
            let msgs = parse_ui_messages(&page.data);
            let active_runs = eng.engine().active_run_ids();
            let streaming = active_runs.iter().any(|id| id == &sid);
            let qs = parse_pending_questions(&eng.engine().list_pending_questions(Some(&sid)));
            let perms = parse_pending_permissions(&eng.engine().list_pending_permissions());
            let todos = eng.engine().get_session_todos(&sid);
            (session, msgs, streaming, qs, perms, todos)
        });
        let eng_ctx = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let usage_res = eng_ctx
                .dispatch_json(
                    "GET",
                    &format!("/api/session/{}/context-usage", sid_ctx),
                    serde_json::Value::Null,
                )
                .await;
            let (tokens, inst_tokens, tools_tokens, conv_tokens) = usage_res
                .ok()
                .map(|v| parse_context_usage_buckets(&v))
                .unwrap_or((0, 0, 0, 0));
            if let Ok((session, msgs, streaming, qs, perms, todos)) = rx.await {
                let todo_summary = if todos.is_empty() {
                    None
                } else {
                    let done = todos
                        .iter()
                        .filter(|t| {
                            t.get("status").and_then(|s| s.as_str()) == Some("completed")
                        })
                        .count();
                    Some(SharedString::from(
                        rust_i18n::t!("chat.tasks_summary", done = done, total = todos.len())
                            .to_string(),
                    ))
                };
                _ = this.update(cx, |panel, cx| {
                    if let Some(s) = session {
                        panel.active_title = s
                            .get("title")
                            .and_then(|v| v.as_str())
                            .filter(|t| !t.trim().is_empty())
                            .map(|t| t.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("chat.new_chat").to_string())
                            .into();
                        let inbox_texts = s
                            .get("inbox")
                            .and_then(|v| v.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| {
                                        x.get("text")
                                            .and_then(|t| t.as_str())
                                            .map(|t| t.to_string())
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        panel.queued_prompts = inbox_texts;
                    }
                    let was_empty = panel.messages.is_empty();
                    let has_msgs = !msgs.is_empty();
                    panel.messages = msgs;
                    if has_msgs && (was_empty || !panel.show_scroll_bottom) {
                        panel.pending_scroll_bottom = true;
                        panel.show_scroll_bottom = false;
                    }
                    panel.is_streaming = streaming;
                    if streaming {
                        panel.start_stream_timer(rust_i18n::t!("chat.thinking_ellipsis").to_string().into(), cx);
                    } else {
                        panel.stop_stream_timer();
                    }
                    panel.context_tokens = tokens;
                    panel.context_instructions_tokens = inst_tokens;
                    panel.context_tools_tokens = tools_tokens;
                    panel.context_conversation_tokens = conv_tokens;
                    panel.todo_summary = todo_summary;
                    panel.questions = qs;
                    panel.permissions = perms;
                    cx.emit(ChatPanelEvent::MessagesUpdated);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn selected_model_json(&self) -> serde_json::Value {
        if let Some(m) = self.model_choices.get(self.model_index) {
            json!({
                "providerID": m.provider_id,
                "id": m.id,
                "variant": REASONING_EFFORTS[self.effort_index]
            })
        } else {
            self.cached_default_model.clone()
        }
    }

    fn select_model(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(choice) = self.model_choices.get(idx).cloned() {
            self.model_index = idx;
            cx.emit(ChatPanelEvent::ModelChanged(choice.label.clone()));
            if let Some(sid) = self.active_session_id.clone() {
                let eng = self.engine.clone();
                let model_val = self.selected_model_json();
                let _ = self.engine.spawn_blocking(move || {
                    let _ = eng.engine().switch_session_model(&sid, model_val);
                });
            }
            cx.notify();
        }
    }

    fn select_effort(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < REASONING_EFFORTS.len() {
            self.effort_index = idx;
            if let Some(sid) = self.active_session_id.clone() {
                let eng = self.engine.clone();
                let model_val = self.selected_model_json();
                let _ = self.engine.spawn_blocking(move || {
                    let _ = eng.engine().switch_session_model(&sid, model_val);
                });
            }
            cx.notify();
        }
    }

    fn attach_file_native(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(rust_i18n::t!("chat.attach_file_prompt").to_string().into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    for p in paths {
                        let full = p.to_string_lossy().to_string();
                        let name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string();
                        if !panel.attached_files.iter().any(|(_, u)| u == &full) {
                            panel.attached_files.push((name, full));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn current_mention_matches(&self) -> Vec<String> {
        match self.mention_query.as_deref() {
            Some(q) => self
                .workspace_files
                .iter()
                .filter(|f| q.is_empty() || f.to_lowercase().contains(q))
                .take(20)
                .cloned()
                .collect(),
            None => Vec::new(),
        }
    }

    fn current_slash_matches(&self) -> Vec<SlashSuggestion> {
        match self.slash_query.as_deref() {
            Some(q) => self
                .slash_commands
                .iter()
                .filter(|c| q.is_empty() || c.name.to_lowercase().contains(q))
                .take(20)
                .cloned()
                .collect(),
            None => Vec::new(),
        }
    }

    fn set_composer_value_with_cursor(
        &self,
        value: String,
        cursor_byte: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clamped = cursor_byte.min(value.len());
        self.composer.update(cx, |c, cx| {
            c.set_value(value, window, cx);
            c.set_selected_range(clamped..clamped, cx);
            c.focus(window, cx);
        });
    }

    fn apply_composer_inline_calc(
        &mut self,
        require_at_end: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (txt, cursor) = {
            let state = self.composer.read(cx);
            (state.value().to_string(), state.selected_range().end)
        };
        let eval_result = if cursor > 0 && cursor < txt.len() && txt.is_char_boundary(cursor) {
            apply_inline_arithmetic(&txt[..cursor], require_at_end)
                .map(|(prefix, next_cursor)| {
                    let mut combined = prefix;
                    combined.push_str(&txt[cursor..]);
                    (combined, next_cursor)
                })
                .or_else(|| {
                    if require_at_end {
                        None
                    } else {
                        apply_inline_arithmetic(&txt, false)
                    }
                })
        } else {
            apply_inline_arithmetic(&txt, require_at_end)
        };
        if let Some((next, next_cursor)) = eval_result {
            self.set_composer_value_with_cursor(next, next_cursor, window, cx);
            self.mention_query = None;
            self.slash_query = None;
            self.popup_selected_index = 0;
            cx.notify();
            return true;
        }
        false
    }

    fn handle_popup_keystroke(
        &mut self,
        ks: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mention_matches = self.current_mention_matches();
        let slash_matches = self.current_slash_matches();
        let total = mention_matches.len() + slash_matches.len();
        if total == 0 {
            if self.calc_enabled && self.attached_files.is_empty() {
                let key = ks.key.to_ascii_lowercase();
                let is_eq = key == "=" || ks.key_char.as_deref() == Some("=");
                let is_space = key == "space" || ks.key_char.as_deref() == Some(" ");
                let is_eval_key = is_eq
                    || is_space
                    || (!ks.modifiers.shift && (key == "enter" || key == "tab"));
                if is_eval_key && self.apply_composer_inline_calc(is_space, window, cx) {
                    return true;
                }
            }
            return false;
        }
        match ks.key.to_ascii_lowercase().as_str() {
            "down" if !ks.modifiers.shift => {
                let next = popup_next_index(self.popup_selected_index, total, 1);
                self.popup_selected_index = next;
                self.popup_scroll.scroll_to_item(next);
                cx.notify();
                true
            }
            "up" if !ks.modifiers.shift => {
                let next = popup_next_index(self.popup_selected_index, total, -1);
                self.popup_selected_index = next;
                self.popup_scroll.scroll_to_item(next);
                cx.notify();
                true
            }
            "escape" => {
                self.mention_query = None;
                self.slash_query = None;
                self.popup_selected_index = 0;
                cx.notify();
                true
            }
            "tab" | "enter" if !ks.modifiers.shift => {
                let idx = self.popup_selected_index.min(total - 1);
                self.popup_selected_index = 0;
                if idx < mention_matches.len() {
                    let path = &mention_matches[idx];
                    let file_name = std::path::Path::new(path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(path);
                    self.insert_suggestion(&format!("@{}", file_name), window, cx);
                } else {
                    let cmd = &slash_matches[idx - mention_matches.len()];
                    if !self.execute_slash_command(&cmd.name, window, cx) {
                        self.insert_suggestion(&format!("/{}", cmd.name), window, cx);
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn insert_suggestion(&mut self, replacement: &str, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.composer.read(cx).value().to_string();
        let next = if let Some((prefix, _)) = current.rsplit_once(char::is_whitespace) {
            format!("{} {} ", prefix, replacement)
        } else {
            format!("{} ", replacement)
        };
        let end = next.len();
        self.set_composer_value_with_cursor(next, end, window, cx);
        self.mention_query = None;
        self.slash_query = None;
        self.popup_selected_index = 0;
        cx.notify();
    }

    pub fn send_current_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_string();
        if text.is_empty() && self.attached_files.is_empty() {
            return;
        }

        if self.attached_files.is_empty() && self.calc_enabled {
            if let Some(result) = try_eval_arithmetic(&text) {
                let end = result.len();
                self.set_composer_value_with_cursor(result, end, window, cx);
                self.mention_query = None;
                self.slash_query = None;
                cx.notify();
                return;
            }
        }

        self.composer.update(cx, |c, cx| c.set_value("", window, cx));
        self.mention_query = None;
        self.slash_query = None;

        if self.attached_files.is_empty() {
            if let Some(cmd) = text.strip_prefix('/') {
                if !cmd.is_empty()
                    && !cmd.contains(char::is_whitespace)
                    && self.execute_slash_command(cmd, window, cx)
                {
                    return;
                }
            }
        }

        if self.is_streaming {
            if let Some(sid) = self.active_session_id.clone() {
                let eng = self.engine.clone();
                let q_text = text.clone();
                let rx = self
                    .engine
                    .spawn_blocking(move || eng.engine().enqueue_session_inbox(&sid, &q_text, "queue"));
                cx.spawn(async move |this, cx| {
                    if rx.await.is_ok() {
                        _ = this.update(cx, |panel, cx| panel.refresh_session_view(cx));
                    }
                })
                .detach();
            }
            return;
        }

        let drained_files: Vec<(String, String)> = self.attached_files.drain(..).collect();
        let optimistic_files: Vec<ChatAttachment> = drained_files
            .iter()
            .map(|(name, uri)| ChatAttachment {
                name: name.clone().into(),
                uri: uri.clone().into(),
            })
            .collect();
        let files_val = if drained_files.is_empty() {
            None
        } else {
            Some(json!(
                drained_files
                    .into_iter()
                    .map(|(name, uri)| json!({ "name": name, "uri": uri }))
                    .collect::<Vec<_>>()
            ))
        };

        self.is_streaming = true;
        self.start_stream_timer(rust_i18n::t!("chat.thinking_ellipsis").to_string().into(), cx);
        self.messages.push(ChatMessageView {
            id: "optimistic-user".to_string(),
            role: ChatRole::User,
            content: text.clone().into(),
            reasoning: None,
            steps: Vec::new(),
            files: optimistic_files,
            time_label: None,
            duration_ms: None,
        });
        self.pending_scroll_bottom = true;
        self.show_scroll_bottom = false;
        cx.notify();

        let eng = self.engine.clone();
        let ws = self.workspace_root.clone();
        let sid_opt = self.active_session_id.clone();
        let model = self.selected_model_json();
        let rx = self.engine.spawn_bg(async move {
            let sid = match sid_opt {
                Some(id) => {
                    let _ = eng.engine().switch_session_model(&id, model);
                    id
                }
                None => {
                    let s = eng.engine().create_session(CreateSessionOptions {
                        directory: ws.clone(),
                        model: Some(model),
                        ..Default::default()
                    });
                    s["id"].as_str().unwrap_or("").to_string()
                }
            };
            let res = eng
                .engine()
                .send_prompt(SendPromptOptions {
                    session_id: sid.clone(),
                    directory: ws,
                    text,
                    agent: None,
                    files: files_val,
                })
                .await;
            (sid, res)
        });

        cx.spawn(async move |this, cx| {
            if let Ok((sid, res)) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    panel.active_session_id = Some(sid);
                    match res {
                        Ok(_) => {
                            panel.refresh_session_view(cx);
                        }
                        Err(err) => {
                            panel.is_streaming = false;
                            panel.stop_stream_timer();
                            let err_text = if err.trim().starts_with("Error from AI provider:") {
                                err.trim().to_string()
                            } else {
                                format!("Error from AI provider: {}", err.trim())
                            };
                            panel.messages.push(ChatMessageView {
                                id: "send-error".to_string(),
                                role: ChatRole::Assistant,
                                content: err_text.into(),
                                reasoning: None,
                                steps: Vec::new(),
                                files: Vec::new(),
                                time_label: None,
                                duration_ms: None,
                            });
                            cx.notify();
                        }
                    }
                });
            }
        })
        .detach();
    }

    fn abort_turn(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        self.engine.engine().abort_session(&sid);
        self.is_streaming = false;
        self.stop_stream_timer();
        cx.notify();
    }

    fn compact_session(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        if self.is_compacting {
            return;
        }
        self.is_compacting = true;
        cx.notify();
        let model = self.selected_model_json();
        let body = json!({
            "providerID": model.get("providerID").cloned().unwrap_or(serde_json::Value::Null),
            "modelID": model.get("id").cloned().unwrap_or(serde_json::Value::Null),
            "model": model
        });
        let eng = self.engine.clone();
        let rx = self
            .engine
            .spawn_bg(async move { eng.engine().summarize_session(&sid, body).await });
        cx.spawn(async move |this, cx| {
            let res = rx.await;
            _ = this.update(cx, |panel, cx| {
                panel.is_compacting = false;
                let err_opt = match res {
                    Ok(Ok(val)) => {
                        if val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
                            val.get("error")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string())
                        } else {
                            None
                        }
                    }
                    Ok(Err(e)) => Some(e),
                    Err(e) => Some(format!("{e:?}")),
                };
                if let Some(err) = err_opt {
                    panel.messages.push(ChatMessageView {
                        id: "compact-error".to_string(),
                        role: ChatRole::Assistant,
                        content: format!("Error from AI provider: {}", err).into(),
                        reasoning: None,
                        steps: Vec::new(),
                        files: Vec::new(),
                        time_label: None,
                        duration_ms: None,
                    });
                    cx.notify();
                } else {
                    panel.refresh_session_view(cx);
                }
            });
        })
        .detach();
    }
}

impl Render for ChatPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let full_model_label = self
            .model_choices
            .get(self.model_index)
            .map(|m| m.label.clone())
            .unwrap_or_else(|| "default".into());
        let short_model_label: SharedString = full_model_label
            .as_ref()
            .rsplit('/')
            .next()
            .unwrap_or(full_model_label.as_ref())
            .to_string()
            .into();
        let effort_label: SharedString = REASONING_EFFORTS[self.effort_index].into();
        let show_thinking = self.show_thinking;
        let composer_focused = self.composer.read(cx).focus_handle(cx).is_focused(window);

        let mention_matches = self.current_mention_matches();
        let slash_matches = self.current_slash_matches();

        div()
            .id("right-chat-panel")
            .v_flex()
            .size_full()
            .min_h_0()
            .bg(cx.theme().sidebar)
            .child(
                div()
                    .h(px(36.))
                    .px_3()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Button::new("chat-close-panel")
                                    .debug_selector(|| "chat-close-panel".into())
                                    .icon(IconName::PanelRightClose)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("chat.hide_panel").to_string())
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(ChatPanelEvent::RequestClosePanel);
                                    })),
                            )
                            .child(if self.editing_title {
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(Input::new(&self.rename_input).xsmall()),
                                    )
                                    .child(
                                        Button::new("chat-rename-save")
                                            .icon(IconName::Check)
                                            .ghost()
                                            .xsmall()
                                            .tooltip(rust_i18n::t!("history.save").to_string())
                                            .on_click(cx.listener(|panel, _, _, cx| {
                                                panel.commit_rename(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("chat-rename-cancel")
                                            .icon(IconName::Close)
                                            .ghost()
                                            .xsmall()
                                            .tooltip(rust_i18n::t!("history.cancel").to_string())
                                            .on_click(cx.listener(|panel, _, _, cx| {
                                                panel.cancel_rename(cx);
                                            })),
                                    )
                                    .into_any_element()
                            } else {
                                div()
                                    .id("chat-active-title")
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .when(self.active_session_id.is_some(), |this| {
                                        this.cursor_pointer().on_click(cx.listener(
                                            |panel, _, window, cx| {
                                                panel.start_rename(window, cx);
                                            },
                                        ))
                                    })
                                    .child(self.active_title.clone())
                                    .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("chat-toggle-thinking")
                                    .icon(if show_thinking {
                                        IconName::Eye
                                    } else {
                                        IconName::EyeOff
                                    })
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("chat.toggle_thinking").to_string())
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.show_thinking = !panel.show_thinking;
                                        panel.sync_thinking_slash_label();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("chat-compact")
                                    .icon(AssetIcon::Minimize2)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("chat.compact_session").to_string())
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.compact_session(cx);
                                    })),
                            )
                            .child(
                                Button::new("chat-search-sessions")
                                    .icon(IconName::Search)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("chat.search_sessions").to_string())
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(ChatPanelEvent::OpenSearchSessions);
                                    })),
                            )
                            .child(
                                Button::new("chat-new")
                                    .icon(AssetIcon::MessageSquarePlus)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("chat.new_chat").to_string())
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.create_new_chat(cx);
                                    })),
                            )
                            .child({
                                let entity = cx.entity().clone();
                                Button::new("chat-session-menu")
                                    .icon(AssetIcon::EllipsisVertical)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("chat.session_options").to_string())
                                    .dropdown_menu(move |menu, _, _| {
                                        let e_del = entity.clone();
                                        let e_ren = entity.clone();
                                        menu.item(
                                            PopupMenuItem::new(rust_i18n::t!("chat.rename_session").to_string()).on_click(
                                                move |_, window, cx| {
                                                    e_ren.update(cx, |panel, cx| {
                                                        panel.start_rename(window, cx);
                                                    });
                                                },
                                            ),
                                        )
                                        .item(
                                            PopupMenuItem::new(rust_i18n::t!("chat.delete_session").to_string()).on_click(
                                                move |_, _, cx| {
                                                    e_del.update(cx, |panel, cx| {
                                                        if let Some(sid) =
                                                            panel.active_session_id.take()
                                                        {
                                                            let eng = panel.engine.clone();
                                                            let _ = panel.engine.spawn_bg(async move {
                                                                let _ = eng
                                                                    .dispatch_json(
                                                                        "DELETE",
                                                                        &format!("/session/{}", sid),
                                                                        serde_json::Value::Null,
                                                                    )
                                                                    .await;
                                                            });
                                                        }
                                                        panel.messages.clear();
                                                        panel.active_title = rust_i18n::t!("chat.new_session").to_string().into();
                                                        panel.editing_title = false;
                                                        cx.notify();
                                                    });
                                                },
                                            ),
                                        )
                                    })
                            }),
                    ),
            )
            .when_some(self.todo_summary.clone(), |this, summary| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(cx.theme().sidebar_border)
                        .bg(cx.theme().background)
                        .text_size(px(11.))
                        .font_features(tabular_nums())
                        .text_color(cx.theme().secondary_foreground)
                        .child(summary),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("chat-message-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.messages_scroll)
                            .pl_3()
                            .pr_6()
                            .py_3()
                            .v_flex()
                            .gap_2()
                    .when(self.messages.is_empty(), |this| {
                        this.child(
                            div()
                                .v_flex()
                                .flex_1()
                                .size_full()
                                .p_6()
                                .gap_3()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .w(px(40.))
                                        .h(px(40.))
                                        .rounded_full()
                                        .bg(cx.theme().secondary)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            arunika_logo(px(18.))
                                                .text_color(cx.theme().secondary_foreground),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("chat.empty_title").to_string()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .text_center()
                                        .child(rust_i18n::t!("chat.empty_desc").to_string()),
                                ),
                        )
                    })
                    .children({
                        let msg_count = self.messages.len();
                        self.messages.iter().enumerate().map(|(ix, msg)| {
                        let is_user = msg.role == ChatRole::User;
                        let is_error = !is_user && msg.content.starts_with("Error from AI provider:");
                        let display_text: SharedString = if is_error {
                            model::format_provider_error_display(&msg.content).into()
                        } else {
                            msg.content.clone()
                        };
                        let copy_text = display_text.clone();
                        let duration_label = if !is_user && !is_error {
                            msg.duration_ms.map(format_duration_label)
                        } else {
                            None
                        };
                        let show_footer = is_user
                            || msg.time_label.is_some()
                            || duration_label.is_some()
                            || !copy_text.is_empty();
                        let msg_id = msg.id.clone();
                        let is_hovered =
                            is_user && self.hovered_msg_id.as_deref() == Some(msg_id.as_str());
                        let menu_panel = cx.entity().clone();
                        let hover_msg_id = msg_id.clone();
                        let ctx_msg_id = msg_id.clone();
                        let ctx_undo_text = display_text.clone();
                        let dd_msg_id = msg_id.clone();
                        let dd_undo_text = display_text.clone();
                        let dd_panel = cx.entity().clone();
                        let row = div()
                            .id(("chat-msg", ix))
                            .v_flex()
                            .w_full()
                            .py_2p5()
                            .gap_1()
                            .when(is_user, |d| {
                                d.items_end().on_hover(cx.listener(
                                    move |panel, hovered: &bool, _, cx| {
                                        if *hovered {
                                            if panel.hovered_msg_id.as_deref()
                                                != Some(hover_msg_id.as_str())
                                            {
                                                panel.hovered_msg_id =
                                                    Some(hover_msg_id.clone());
                                                cx.notify();
                                            }
                                        } else if panel.hovered_msg_id.as_deref()
                                            == Some(hover_msg_id.as_str())
                                        {
                                            panel.hovered_msg_id = None;
                                            cx.notify();
                                        }
                                    },
                                ))
                            })
                            .when(!is_user, |d| d.items_start())
                            .when(!msg.files.is_empty(), |d| {
                                d.child(
                                    div()
                                        .h_flex()
                                        .flex_wrap()
                                        .gap_1p5()
                                        .when(is_user, |r| r.justify_end())
                                        .children(msg.files.iter().enumerate().map(|(fx, att)| {
                                            if let Some(path) = att.local_image_path() {
                                                let lb_name = att.name.clone();
                                                let lb_path = path.clone();
                                                div()
                                                    .id(("chat-msg-img", ix * 1000 + fx))
                                                    .w(px(180.))
                                                    .h(px(120.))
                                                    .rounded_lg()
                                                    .overflow_hidden()
                                                    .border_1()
                                                    .border_color(cx.theme().border)
                                                    .bg(cx.theme().secondary)
                                                    .cursor_pointer()
                                                    .hover(|s| s.border_color(cx.theme().ring))
                                                    .on_click(cx.listener(move |p, _, _, cx| {
                                                        p.preview_image = Some((
                                                            lb_name.clone(),
                                                            lb_path.clone(),
                                                        ));
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        img(path)
                                                            .w_full()
                                                            .h_full()
                                                            .object_fit(ObjectFit::Cover),
                                                    )
                                                    .into_any_element()
                                            } else {
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .px_2()
                                                    .py(px(2.))
                                                    .rounded_full()
                                                    .bg(cx.theme().secondary)
                                                    .border_1()
                                                    .border_color(cx.theme().border)
                                                    .text_size(px(11.))
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .child(
                                                        crate::assets::file_icon(
                                                            att.name.as_ref(),
                                                            "",
                                                            cx.theme().muted_foreground,
                                                        )
                                                        .size_3(),
                                                    )
                                                    .child(att.name.clone())
                                                    .into_any_element()
                                            }
                                        })),
                                )
                            })
                            .when(!display_text.is_empty(), |d| {
                                if !is_user && !is_error {
                                    d.child(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .text_size(px(12.))
                                            .text_color(cx.theme().foreground)
                                            .child(
                                                TextView::markdown(("chat-md", ix), display_text)
                                                    .selectable(true),
                                            ),
                                    )
                                } else {
                                    d.child(
                                        div()
                                            .w_full()
                                            .when(is_user, |t| t.text_right())
                                            .text_size(if is_error { px(11.) } else { px(12.) })
                                            .text_color(if is_error {
                                                cx.theme().danger
                                            } else {
                                                cx.theme().foreground
                                            })
                                            .child(display_text),
                                    )
                                }
                            })
                            .when(show_thinking, |d| {
                                d.when_some(
                                    msg.reasoning
                                        .clone()
                                        .filter(|r| !r.trim().is_empty()),
                                    |d2, r| {
                                    let thought_label: SharedString = match msg.duration_ms {
                                        Some(ms) => rust_i18n::t!(
                                            "chat.thought_for",
                                            duration = format_duration_label(ms)
                                        )
                                        .to_string()
                                        .into(),
                                        None => rust_i18n::t!("chat.thinking").to_string().into(),
                                    };
                                    d2.child(
                                        div()
                                            .v_flex()
                                            .w_full()
                                            .min_w_0()
                                            .py_0p5()
                                            .pl_2p5()
                                            .gap_1p5()
                                            .border_l_2()
                                            .border_color(cx.theme().border)
                                            .font_family(cx.theme().mono_font_family.clone())
                                            .child(
                                                div()
                                                    .id(("thought-icon", ix))
                                                    .h_flex()
                                                    .items_center()
                                                    .tooltip(move |window, cx| {
                                                        Tooltip::new(thought_label.clone())
                                                            .build(window, cx)
                                                    })
                                                    .child(
                                                        Icon::new(AssetIcon::Brain)
                                                            .size(px(14.))
                                                            .text_color(cx.theme().warning),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_w_0()
                                                    .text_size(px(12.))
                                                    .line_height(px(18.))
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(r),
                                            ),
                                    )
                                })
                            })
                            .when(!msg.steps.is_empty(), |d| {
                                let msg_id = msg.id.clone();
                                let mut terminal_steps: Vec<(usize, model::ExecutionStep)> = Vec::new();
                                let mut other_steps: Vec<(usize, model::ExecutionStep)> = Vec::new();
                                for (si, st) in msg.steps.iter().cloned().enumerate() {
                                    if st.is_terminal() {
                                        terminal_steps.push((si, st));
                                    } else {
                                        other_steps.push((si, st));
                                    }
                                }
                                let group_open = self.expanded_work_groups.contains(&msg_id);
                                let header_label: SharedString = match msg.duration_ms {
                                    Some(ms) => rust_i18n::t!("chat.worked_for", duration = format_duration_label(ms)).to_string().into(),
                                    None if other_steps.len() == 1 => rust_i18n::t!("chat.worked_one_step").to_string().into(),
                                    None => rust_i18n::t!("chat.worked_steps", count = other_steps.len()).to_string().into(),
                                };
                                let chevron = if group_open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                };
                                let entity_group = cx.entity().clone();
                                let toggle_id = msg_id.clone();
                                let expanded_steps_snapshot = self.expanded_steps.clone();
                                let entity_steps = cx.entity().clone();
                                let entity_terms = cx.entity().clone();

                                d.when(!other_steps.is_empty(), |d2| {
                                    d2.child(
                                        Collapsible::new()
                                            .open(group_open)
                                            .w_full()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!("work-group-{}", ix)))
                                                    .h_flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .cursor_pointer()
                                                    .text_size(px(12.))
                                                    .text_color(cx.theme().muted_foreground)
                                                    .on_click(move |_, _, cx| {
                                                        entity_group.update(cx, |panel, cx| {
                                                            if !panel.expanded_work_groups.remove(&toggle_id) {
                                                                panel.expanded_work_groups.insert(toggle_id.clone());
                                                            }
                                                            cx.notify();
                                                        });
                                                    })
                                                    .child(header_label)
                                                    .child(
                                                        Icon::new(chevron)
                                                            .size(px(12.))
                                                            .text_color(cx.theme().muted_foreground),
                                                    ),
                                            )
                                            .content(
                                                div()
                                                    .v_flex()
                                                    .w_full()
                                                    .pl_3()
                                                    .gap_1()
                                                    .children(other_steps.into_iter().map(|(si, st)| {
                                                        let step_key = format!("{}:{}", msg_id, si);
                                                        let has_detail = st.detail.is_some();
                                                        let step_open = has_detail && expanded_steps_snapshot.contains(&step_key);
                                                        let entity_st = entity_steps.clone();
                                                        let step_chev = if step_open {
                                                            IconName::ChevronDown
                                                        } else {
                                                            IconName::ChevronRight
                                                        };
                                                        let row_id = SharedString::from(format!("work-step-{}-{}", ix, si));
                                                        Collapsible::new()
                                                            .open(step_open)
                                                            .w_full()
                                                            .gap_1()
                                                            .child(
                                                                div()
                                                                    .id(row_id)
                                                                    .h_flex()
                                                                    .w_full()
                                                                    .items_center()
                                                                    .justify_between()
                                                                    .gap_2()
                                                                    .when(has_detail, |r| {
                                                                        r.cursor_pointer().on_click(move |_, _, cx| {
                                                                            entity_st.update(cx, |panel, cx| {
                                                                                if !panel.expanded_steps.remove(&step_key) {
                                                                                    panel.expanded_steps.insert(step_key.clone());
                                                                                }
                                                                                cx.notify();
                                                                            });
                                                                        })
                                                                    })
                                                                    .child(
                                                                        div()
                                                                            .h_flex()
                                                                            .items_center()
                                                                            .gap_1()
                                                                            .min_w_0()
                                                                            .text_size(px(11.5))
                                                                            .text_color(cx.theme().secondary_foreground)
                                                                            .child(st.label.clone())
                                                                            .when(has_detail, |r| {
                                                                                r.child(
                                                                                    Icon::new(step_chev)
                                                                                        .size(px(11.))
                                                                                        .text_color(cx.theme().muted_foreground),
                                                                                )
                                                                            }),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(11.))
                                                                            .text_color(cx.theme().muted_foreground)
                                                                            .child(st.status.clone()),
                                                                    ),
                                                            )
                                                            .content(
                                                                GroupBox::new()
                                                                    .fill()
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(11.))
                                                                            .text_color(cx.theme().foreground)
                                                                            .child(st.detail.clone().unwrap_or_default()),
                                                                    ),
                                                            )
                                                    })),
                                            ),
                                    )
                                })
                                .children(terminal_steps.into_iter().map(|(si, st)| {
                                    let term_key = format!("{}:term:{}", msg_id, si);
                                    let term_open = expanded_steps_snapshot.contains(&term_key);
                                    let entity_tm = entity_terms.clone();
                                    let term_chev = if term_open {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    };
                                    let cmd_preview: SharedString = st
                                        .command
                                        .clone()
                                        .unwrap_or_else(|| st.label.clone());
                                    let status_lower = st.status.to_ascii_lowercase();
                                    let status_tag = if status_lower == "failed" || status_lower == "error" {
                                        Tag::danger().outline().small().child(st.status.clone())
                                    } else if status_lower == "running" {
                                        Tag::warning().outline().small().child(st.status.clone())
                                    } else {
                                        Tag::success().outline().small().child(st.status.clone())
                                    };
                                    let body_cmd = st.command.clone();
                                    let body_out = st.output.clone().or_else(|| {
                                        if body_cmd.is_none() {
                                            st.detail.clone()
                                        } else {
                                            None
                                        }
                                    });
                                    let term_id = SharedString::from(format!("term-step-{}-{}", ix, si));
                                    let mut surface_style = StyleRefinement::default();
                                    surface_style.padding.top = Some(px(8.).into());
                                    surface_style.padding.bottom = Some(px(8.).into());
                                    surface_style.padding.left = Some(px(10.).into());
                                    surface_style.padding.right = Some(px(10.).into());
                                    surface_style.gap.height = Some(px(6.).into());

                                    Collapsible::new()
                                        .open(term_open)
                                        .w_full()
                                        .gap_1()
                                        .child(
                                            div()
                                                .id(term_id)
                                                .h_flex()
                                                .w_full()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .px_2p5()
                                                .py_1p5()
                                                .rounded(cx.theme().radius)
                                                .bg(cx.theme().secondary)
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .hover(|s| s.bg(cx.theme().list_hover))
                                                .cursor_pointer()
                                                .on_click(move |_, _, cx| {
                                                    entity_tm.update(cx, |panel, cx| {
                                                        if !panel.expanded_steps.remove(&term_key) {
                                                            panel.expanded_steps.insert(term_key.clone());
                                                        }
                                                        cx.notify();
                                                    });
                                                })
                                                .child(
                                                    div()
                                                        .h_flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .min_w_0()
                                                        .flex_1()
                                                        .child(
                                                            Icon::new(AssetIcon::Terminal)
                                                                .size(px(12.))
                                                                .text_color(cx.theme().muted_foreground),
                                                        )
                                                        .child(
                                                            div()
                                                                .min_w_0()
                                                                .truncate()
                                                                .font_family(cx.theme().mono_font_family.clone())
                                                                .text_size(px(11.))
                                                                .text_color(cx.theme().foreground)
                                                                .child(cmd_preview),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .h_flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .flex_shrink_0()
                                                        .child(status_tag)
                                                        .child(
                                                            Icon::new(term_chev)
                                                                .size(px(12.))
                                                                .text_color(cx.theme().muted_foreground),
                                                        ),
                                                ),
                                        )
                                        .content(
                                            GroupBox::new()
                                                .fill()
                                                .content_style(surface_style)
                                                .when_some(body_cmd, |g, cmd| {
                                                    g.child(
                                                        div()
                                                            .w_full()
                                                            .font_family(cx.theme().mono_font_family.clone())
                                                            .text_size(px(11.))
                                                            .text_color(cx.theme().foreground)
                                                            .child(format!("$ {}", cmd)),
                                                    )
                                                })
                                                .when_some(body_out, |g, out| {
                                                    g.child(
                                                        div()
                                                            .w_full()
                                                            .max_h(px(240.))
                                                            .overflow_hidden()
                                                            .font_family(cx.theme().mono_font_family.clone())
                                                            .text_size(px(11.))
                                                            .text_color(cx.theme().muted_foreground)
                                                            .child(out),
                                                    )
                                                }),
                                        )
                                }))
                            })
                            .when(show_footer, |d| {
                                d.child(
                                    div()
                                        .h_flex()
                                        .w_full()
                                        .items_center()
                                        .gap_2()
                                        .pt_0p5()
                                        .when(is_user, |f| f.justify_end())
                                        .when(!is_user, |f| f.justify_start())
                                        .when_some(msg.time_label.clone(), |f, ts| {
                                            f.child(
                                                div()
                                                    .text_size(px(10.))
                                                    .font_features(tabular_nums())
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(ts),
                                            )
                                        })
                                        .when_some(duration_label, |f, dur| {
                                            f.child(
                                                div()
                                                    .text_size(px(10.))
                                                    .font_features(tabular_nums())
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(dur),
                                            )
                                        })
                                        .when(!copy_text.is_empty(), |f| {
                                            let copy_tooltip: SharedString =
                                                rust_i18n::t!("chat.copy").to_string().into();
                                            f.child(
                                                div()
                                                    .id(("chat-copy-msg", ix))
                                                    .w(px(16.))
                                                    .h(px(16.))
                                                    .flex_shrink_0()
                                                    .h_flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .rounded(px(4.))
                                                    .cursor_pointer()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .hover(|s| {
                                                        s.bg(cx.theme().list_hover)
                                                            .text_color(cx.theme().foreground)
                                                    })
                                                    .tooltip(move |window, cx| {
                                                        Tooltip::new(copy_tooltip.clone())
                                                            .build(window, cx)
                                                    })
                                                    .on_click(move |_, _, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(
                                                                copy_text.to_string(),
                                                            ),
                                                        );
                                                    })
                                                    .child(
                                                        copy_thin_icon(px(10.))
                                                            .text_color(cx.theme().muted_foreground),
                                                    ),
                                            )
                                        })
                                        .when(is_user, |f| {
                                            f.child(
                                                div()
                                                    .opacity(if is_hovered { 1.0 } else { 0.0 })
                                                    .child(
                                                        Button::new(("chat-user-msg-menu", ix))
                                                            .icon(AssetIcon::EllipsisVertical)
                                                            .ghost()
                                                            .xsmall()
                                                            .tooltip(
                                                                rust_i18n::t!("chat.message_options")
                                                                    .to_string(),
                                                            )
                                                            .dropdown_menu(move |menu, _, _| {
                                                                let p_undo = dd_panel.clone();
                                                                let p_del = dd_panel.clone();
                                                                let id_undo = dd_msg_id.clone();
                                                                let id_del = dd_msg_id.clone();
                                                                let txt_undo = dd_undo_text.clone();
                                                                menu.item(
                                                                    PopupMenuItem::new(
                                                                        rust_i18n::t!(
                                                                            "chat.undo_message"
                                                                        )
                                                                        .to_string(),
                                                                    )
                                                                    .icon(AssetIcon::Undo2)
                                                                    .on_click(
                                                                        move |_, window, cx| {
                                                                            p_undo.update(
                                                                                cx,
                                                                                |panel, cx| {
                                                                                    panel.undo_user_message(
                                                                                        id_undo.clone(),
                                                                                        txt_undo.clone(),
                                                                                        window,
                                                                                        cx,
                                                                                    );
                                                                                },
                                                                            );
                                                                        },
                                                                    ),
                                                                )
                                                                .item(
                                                                    PopupMenuItem::new(
                                                                        rust_i18n::t!(
                                                                            "chat.delete_message"
                                                                        )
                                                                        .to_string(),
                                                                    )
                                                                    .icon(AssetIcon::Trash)
                                                                    .on_click(move |_, _, cx| {
                                                                        p_del.update(
                                                                            cx,
                                                                            |panel, cx| {
                                                                                panel.delete_user_message(
                                                                                    id_del.clone(),
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        );
                                                                    }),
                                                                )
                                                            }),
                                                    ),
                                            )
                                        }),
                                )
                            });
                        let elem = if is_user {
                            row.context_menu(move |menu, _, _| {
                                let p_undo = menu_panel.clone();
                                let p_del = menu_panel.clone();
                                let id_undo = ctx_msg_id.clone();
                                let id_del = ctx_msg_id.clone();
                                let txt_undo = ctx_undo_text.clone();
                                menu.item(
                                    PopupMenuItem::new(
                                        rust_i18n::t!("chat.undo_message").to_string(),
                                    )
                                    .icon(AssetIcon::Undo2)
                                    .on_click(move |_, window, cx| {
                                        p_undo.update(cx, |panel, cx| {
                                            panel.undo_user_message(
                                                id_undo.clone(),
                                                txt_undo.clone(),
                                                window,
                                                cx,
                                            );
                                        });
                                    }),
                                )
                                .item(
                                    PopupMenuItem::new(
                                        rust_i18n::t!("chat.delete_message").to_string(),
                                    )
                                    .icon(AssetIcon::Trash)
                                    .on_click(move |_, _, cx| {
                                        p_del.update(cx, |panel, cx| {
                                            panel.delete_user_message(id_del.clone(), cx);
                                        });
                                    }),
                                )
                            })
                            .into_any_element()
                        } else {
                            row.into_any_element()
                        };
                        if ix + 1 < msg_count {
                            div()
                                .v_flex()
                                .w_full()
                                .child(elem)
                                .child(
                                    div()
                                        .w_full()
                                        .h_flex()
                                        .justify_center()
                                        .child(
                                            Separator::horizontal()
                                                .w(gpui_kit::relative(0.45)),
                                        ),
                                )
                                .into_any_element()
                        } else {
                            elem
                        }
                    }).collect::<Vec<_>>()})
                    .when(self.is_streaming || self.is_compacting, |this| {
                        let elapsed = self.stream_elapsed_secs;
                        let elapsed_text = if self.is_compacting || elapsed == 0 {
                            None
                        } else if elapsed < 60 {
                            Some(format!("({}s)", elapsed))
                        } else {
                            Some(format!("({}m {}s)", elapsed / 60, elapsed % 60))
                        };
                        let status_label: SharedString = if self.is_compacting {
                            rust_i18n::t!("chat.compacting_ellipsis").to_string().into()
                        } else {
                            self.stream_status_label.clone()
                        };
                        this.child(
                            div()
                                .id("chat-streaming-indicator")
                                .h_flex()
                                .w_full()
                                .items_center()
                                .gap_1p5()
                                .py_1p5()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(DotRingLoader::new(
                                    "chat-dot-ring-loader",
                                    cx.theme().foreground,
                                    16.,
                                ))
                                .child(ShimmerText::new(
                                    "chat-thinking-shimmer",
                                    status_label,
                                    cx.theme().muted_foreground,
                                    cx.theme().foreground,
                                ))
                                .when_some(elapsed_text, |d, t| {
                                    d.child(
                                        div()
                                            .font_features(tabular_nums())
                                            .text_color(cx.theme().muted_foreground)
                                            .child(t),
                                    )
                                }),
                        )
                    })
                    .children(self.questions.iter().enumerate().map(|(ix, q)| {
                        let q_id = q.id.clone();
                        let q_id_rej = q.id.clone();
                        div()
                            .id(("chat-qcard", ix))
                            .v_flex()
                            .p_3()
                            .gap_2()
                            .rounded_lg()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().popover)
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(q.header.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().secondary_foreground)
                                    .child(q.question.clone()),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .flex_wrap()
                                    .gap_1()
                                    .children(q.options.iter().enumerate().map(|(oix, opt)| {
                                        let ans = opt.label.to_string();
                                        let rid = q_id.clone();
                                        Button::new(("qopt", ix * 100 + oix))
                                            .label(opt.label.clone())
                                            .secondary()
                                            .xsmall()
                                            .on_click(cx.listener(move |p, _, _, cx| {
                                                p.engine
                                                    .engine()
                                                    .reply_question(&rid, vec![vec![ans.clone()]]);
                                                p.refresh_session_view(cx);
                                            }))
                                    }))
                                    .child(
                                        Button::new(("qrej", ix))
                                            .label(rust_i18n::t!("chat.dismiss").to_string())
                                            .ghost()
                                            .xsmall()
                                            .on_click(cx.listener(move |p, _, _, cx| {
                                                p.engine.engine().reject_question(&q_id_rej);
                                                p.refresh_session_view(cx);
                                            })),
                                    ),
                            )
                    }))
                    .children(self.permissions.iter().enumerate().map(|(ix, perm)| {
                        let pid_once = perm.id.clone();
                        let pid_always = perm.id.clone();
                        let pid_reject = perm.id.clone();
                        let perm_lower = perm.permission.to_ascii_lowercase();
                        let is_shell = matches!(
                            perm_lower.as_str(),
                            "bash" | "run_command" | "powershell" | "shell" | "terminal" | "cmd"
                        );
                        let perm_icon = if is_shell {
                            AssetIcon::Terminal
                        } else {
                            AssetIcon::Lock
                        };
                        let pattern_display: SharedString = if is_shell {
                            format!("$ {}", perm.patterns).into()
                        } else {
                            perm.patterns.clone()
                        };
                        let mut card_style = StyleRefinement::default();
                        card_style.padding.top = Some(px(10.).into());
                        card_style.padding.bottom = Some(px(10.).into());
                        card_style.padding.left = Some(px(12.).into());
                        card_style.padding.right = Some(px(12.).into());
                        card_style.gap.height = Some(px(8.).into());
                        let mut cmd_style = StyleRefinement::default();
                        cmd_style.padding.top = Some(px(6.).into());
                        cmd_style.padding.bottom = Some(px(6.).into());
                        cmd_style.padding.left = Some(px(10.).into());
                        cmd_style.padding.right = Some(px(10.).into());
                        cmd_style.gap.height = Some(px(4.).into());

                        GroupBox::new()
                            .outline()
                            .id(("chat-pcard", ix))
                            .content_style(card_style)
                            .child(
                                div()
                                    .h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w_0()
                                            .child(
                                                Icon::new(perm_icon)
                                                    .size(px(13.))
                                                    .text_color(cx.theme().warning),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                                    .child(
                                                        rust_i18n::t!(
                                                            "chat.permission_prefix",
                                                            name = perm.permission
                                                        )
                                                        .to_string(),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        Tag::warning()
                                            .outline()
                                            .small()
                                            .child(rust_i18n::t!("chat.permission_badge").to_string()),
                                    ),
                            )
                            .child(Separator::horizontal())
                            .child(
                                GroupBox::new()
                                    .fill()
                                    .content_style(cmd_style)
                                    .child(
                                        div()
                                            .w_full()
                                            .font_family(cx.theme().mono_font_family.clone())
                                            .text_size(px(11.))
                                            .text_color(cx.theme().foreground)
                                            .child(pattern_display),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_end()
                                    .gap_1p5()
                                    .child(
                                        Button::new(("prej", ix))
                                            .label(rust_i18n::t!("chat.deny").to_string())
                                            .danger()
                                            .outline()
                                            .xsmall()
                                            .on_click(cx.listener(move |p, _, _, cx| {
                                                p.engine
                                                    .engine()
                                                    .reply_permission(&pid_reject, "reject", None);
                                                p.refresh_session_view(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new(("palways", ix))
                                            .label(rust_i18n::t!("chat.always").to_string())
                                            .secondary()
                                            .xsmall()
                                            .on_click(cx.listener(move |p, _, _, cx| {
                                                p.engine.engine().reply_permission(
                                                    &pid_always,
                                                    "always",
                                                    None,
                                                );
                                                p.refresh_session_view(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new(("ponce", ix))
                                            .label(rust_i18n::t!("chat.allow_once").to_string())
                                            .primary()
                                            .xsmall()
                                            .on_click(cx.listener(move |p, _, _, cx| {
                                                p.engine
                                                    .engine()
                                                    .reply_permission(&pid_once, "once", None);
                                                p.refresh_session_view(cx);
                                            })),
                                    ),
                            )
                    })),
                    )
                    .vertical_scrollbar(&self.messages_scroll)
                    .child(
                        canvas(
                            |_, _, _| (),
                            {
                                let scroll = self.messages_scroll.clone();
                                let weak = cx.entity().downgrade();
                                let prev = self.show_scroll_bottom;
                                let pending_scroll = self.pending_scroll_bottom;
                                move |_, _, _, cx| {
                                    let offset_y = f32::from(scroll.offset().y);
                                    let max_y = f32::from(scroll.max_offset().y).max(0.0);
                                    if pending_scroll {
                                        let weak = weak.clone();
                                        cx.defer(move |cx| {
                                            _ = weak.update(cx, |panel, cx| {
                                                if max_y > 0.0 {
                                                    panel.messages_scroll.set_offset(point(px(0.), px(-max_y)));
                                                    panel.pending_scroll_bottom = false;
                                                    panel.show_scroll_bottom = false;
                                                    cx.notify();
                                                } else if panel.messages.is_empty() {
                                                    panel.pending_scroll_bottom = false;
                                                    panel.show_scroll_bottom = false;
                                                }
                                            });
                                        });
                                        return;
                                    }
                                    let next = should_show_scroll_to_bottom(offset_y, max_y);
                                    if next != prev {
                                        let weak = weak.clone();
                                        cx.defer(move |cx| {
                                            _ = weak.update(cx, |panel, cx| {
                                                if panel.show_scroll_bottom != next {
                                                    panel.show_scroll_bottom = next;
                                                    cx.notify();
                                                }
                                            });
                                        });
                                    }
                                }
                            },
                        )
                        .absolute()
                        .w(px(0.))
                        .h(px(0.)),
                    )
                    .when(self.show_scroll_bottom, |this| {
                        this.child(
                            div()
                                .absolute()
                                .bottom(px(12.))
                                .left_0()
                                .right_0()
                                .h_flex()
                                .justify_center()
                                .child(
                                    div()
                                        .rounded_full()
                                        .bg(cx.theme().popover)
                                        .child(
                                            Button::new("chat-scroll-to-bottom")
                                                .icon(Icon::new(IconName::ArrowDown).size_4())
                                                .secondary()
                                                .outline()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .w(px(30.))
                                                .h(px(30.))
                                                .p_0()
                                                .tooltip(
                                                    rust_i18n::t!("chat.scroll_to_bottom")
                                                        .to_string(),
                                                )
                                                .on_click(cx.listener(|panel, _, _, cx| {
                                                    panel.scroll_messages_to_bottom(cx);
                                                })),
                                        ),
                                ),
                        )
                    }),
            )
            .when(!self.queued_prompts.is_empty(), |this| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .border_t_1()
                        .border_color(cx.theme().sidebar_border)
                        .text_size(px(11.))
                        .text_color(cx.theme().muted_foreground)
                        .font_features(tabular_nums())
                        .child(rust_i18n::t!("chat.queued_prompts", count = self.queued_prompts.len()).to_string()),
                )
            })
            .when(!mention_matches.is_empty() || !slash_matches.is_empty(), |this| {
                let total_items = mention_matches.len() + slash_matches.len();
                let selected_idx = self.popup_selected_index.min(total_items.saturating_sub(1));
                let show_slash_header = !slash_matches.is_empty() && mention_matches.is_empty();
                let mut list = div()
                    .id("chat-popup-list")
                    .v_flex()
                    .w_full()
                    .min_w_0()
                    .max_h(px(190.))
                    .overflow_y_scroll()
                    .track_scroll(&self.popup_scroll)
                    .p_1()
                    .gap_0p5();
                for (ix, path) in mention_matches.iter().enumerate() {
                    let p = std::path::Path::new(path);
                    let file_name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(path)
                        .to_string();
                    let parent_dir = p
                        .parent()
                        .and_then(|d| d.to_str())
                        .unwrap_or("")
                        .replace('\\', "/");
                    let token = format!("@{}", file_name);
                    let is_active = ix == selected_idx;
                    list = list.child(
                        div()
                            .id(("chat-mention", ix))
                            .h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1p5()
                            .rounded_lg()
                            .cursor_pointer()
                            .when(is_active, |d| d.bg(cx.theme().list_active))
                            .hover(|s| s.bg(cx.theme().list_hover))
                            .on_click(cx.listener(move |p, _, window, cx| {
                                p.popup_selected_index = 0;
                                p.insert_suggestion(&token, window, cx);
                            }))
                            .child(
                                crate::assets::file_icon(
                                    &file_name,
                                    "",
                                    if is_active {
                                        cx.theme().foreground
                                    } else {
                                        cx.theme().muted_foreground
                                    },
                                )
                                .size_3p5()
                                .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_medium()
                                    .flex_shrink_0()
                                    .text_color(cx.theme().foreground)
                                    .child(file_name),
                            )
                            .when(!parent_dir.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(parent_dir),
                                )
                            }),
                    );
                }
                for (ix, cmd) in slash_matches.iter().enumerate() {
                    let cmd_name = cmd.name.clone();
                    let token = format!("/{}", cmd.name);
                    let display_cmd = token.clone();
                    let is_active = mention_matches.len() + ix == selected_idx;
                    let cmd_icon = slash_command_icon(&cmd.name);
                    list = list.child(
                        div()
                            .id(("chat-slash", ix))
                            .h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1p5()
                            .rounded_lg()
                            .cursor_pointer()
                            .when(is_active, |d| d.bg(cx.theme().list_active))
                            .hover(|s| s.bg(cx.theme().list_hover))
                            .on_click(cx.listener(move |p, _, window, cx| {
                                p.popup_selected_index = 0;
                                if !p.execute_slash_command(&cmd_name, window, cx) {
                                    p.insert_suggestion(&token, window, cx);
                                }
                            }))
                            .child(
                                Icon::new(cmd_icon)
                                    .size_3p5()
                                    .flex_shrink_0()
                                    .text_color(if is_active {
                                        cx.theme().foreground
                                    } else {
                                        cx.theme().muted_foreground
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .flex_shrink_0()
                                    .text_color(cx.theme().foreground)
                                    .child(display_cmd),
                            )
                            .when(!cmd.description.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(cmd.description.clone()),
                                )
                            }),
                    );
                }
                this.child(
                    div().px_3().pb_1().bg(cx.theme().sidebar).child(
                        div()
                            .v_flex()
                            .w_full()
                            .min_w_0()
                            .max_h(px(224.))
                            .rounded_xl()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().popover)
                            .overflow_hidden()
                            .when(show_slash_header, |d| {
                                d.child(
                                    div()
                                        .px_3()
                                        .py_1p5()
                                        .border_b_1()
                                        .border_color(cx.theme().border)
                                        .text_size(px(11.))
                                        .font_semibold()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("chat.slash_commands").to_string()),
                                )
                            })
                            .child(list),
                    ),
                )
            })
            .child(
                div()
                    .p_3()
                    .bg(cx.theme().sidebar)
                    .child(
                        div()
                            .id("chat-composer-card")
                            .v_flex()
                            .w_full()
                            .p_2()
                            .gap_2()
                            .rounded_xl()
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(if composer_focused {
                                cx.theme().ring
                            } else {
                                cx.theme().input
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|panel, _, window, cx| {
                                    if !window.default_prevented() {
                                        panel.composer.update(cx, |c, cx| c.focus(window, cx));
                                    }
                                }),
                            )
                            .when(!self.attached_files.is_empty(), |d| {
                                d.child(div().h_flex().flex_wrap().gap_1p5().children(
                                    self.attached_files.iter().enumerate().map(|(ix, (name, uri))| {
                                        let thumb_path = image_local_path(uri);
                                        let lb_name: SharedString = name.clone().into();
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .pl(if thumb_path.is_some() { px(4.) } else { px(8.) })
                                            .pr_1()
                                            .py(px(3.))
                                            .rounded_lg()
                                            .bg(cx.theme().background)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .text_size(px(11.))
                                            .text_color(cx.theme().secondary_foreground)
                                            .when_some(thumb_path, |chip, path| {
                                                let lb_path = path.clone();
                                                chip.child(
                                                    div()
                                                        .id(("chat-attach-thumb", ix))
                                                        .w(px(28.))
                                                        .h(px(28.))
                                                        .rounded_md()
                                                        .overflow_hidden()
                                                        .border_1()
                                                        .border_color(cx.theme().border)
                                                        .flex_shrink_0()
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(move |p, _, _, cx| {
                                                            p.preview_image = Some((
                                                                lb_name.clone(),
                                                                lb_path.clone(),
                                                            ));
                                                            cx.notify();
                                                        }))
                                                        .child(
                                                            img(path)
                                                                .w_full()
                                                                .h_full()
                                                                .object_fit(ObjectFit::Cover),
                                                        ),
                                                )
                                            })
                                            .child(name.clone())
                                            .child(
                                                Button::new(("chat-attach-rm", ix))
                                                    .icon(IconName::Close)
                                                    .ghost()
                                                    .xsmall()
                                                    .on_click(cx.listener(move |p, _, _, cx| {
                                                        p.remove_attachment(ix, cx);
                                                    })),
                                            )
                                    }),
                                ))
                            })
                            .child({
                                let panel_entity = cx.entity();
                                let inline_calc =
                                    if self.calc_enabled && self.attached_files.is_empty() {
                                        let txt = self.composer.read(cx).value();
                                        find_inline_arithmetic(txt.as_ref()).map(|(_, val)| val)
                                    } else {
                                        None
                                    };
                                div()
                                    .debug_selector(|| "chat-composer-input".into())
                                    .h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                Textarea::new(&self.composer)
                                                    .appearance(false)
                                                    .bordered(false)
                                                    .w_full()
                                                    .text_size(px(12.))
                                                    .on_paste(move |item, _, cx| {
                                                        panel_entity.update(cx, |p, cx| {
                                                            p.handle_paste_item(item, cx)
                                                        })
                                                    }),
                                            ),
                                    )
                                    .when_some(inline_calc, |d, result| {
                                        d.child(
                                            div()
                                                .id("chat-calc-inline")
                                                .flex_shrink_0()
                                                .pr_1()
                                                .text_size(px(12.))
                                                .font_semibold()
                                                .font_features(tabular_nums())
                                                .text_color(cx.theme().muted_foreground)
                                                .cursor_pointer()
                                                .hover(|s| s.text_color(cx.theme().foreground))
                                                .on_click(cx.listener(move |p, _, window, cx| {
                                                    p.apply_composer_inline_calc(false, window, cx);
                                                }))
                                                .child(format!("= {}", result)),
                                        )
                                    })
                            })
                            .child(
                                div()
                                    .h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                Button::new("chat-attach")
                                                    .icon(AssetIcon::Paperclip)
                                                    .ghost()
                                                    .xsmall()
                                                    .rounded(ButtonRounded::Size(px(999.)))
                                                    .tooltip(rust_i18n::t!("chat.attach_file").to_string())
                                                    .on_click(cx.listener(|p, _, _, cx| {
                                                        p.attach_file_native(cx);
                                                    })),
                                            )
                                            .child({
                                                let choices = self.model_choices.clone();
                                                let active_idx = self.model_index;
                                                let active_provider = choices
                                                    .get(active_idx)
                                                    .map(|c| c.provider_id.to_ascii_uppercase())
                                                    .unwrap_or_else(|| "MODEL".to_string());
                                                let grouped = group_models_by_provider(&choices);
                                                let panel_for_open = cx.entity();
                                                let panel_for_select = cx.entity();
                                                div()
                                                    .min_w_0()
                                                    .flex_shrink(1.0)
                                                    .overflow_hidden()
                                                    .child(
                                                        Popover::new("chat-model-popover")
                                                            .anchor(Anchor::BottomLeft)
                                                            .p_0()
                                                            .trigger_style(
                                                                StyleRefinement::default()
                                                                    .min_w_0()
                                                                    .max_w_full()
                                                                    .flex_shrink(1.0)
                                                                    .overflow_hidden(),
                                                            )
                                                            .open(self.model_menu_open)
                                                            .on_open_change(move |open, _, cx| {
                                                                panel_for_open.update(cx, |p, cx| {
                                                                    if p.model_menu_open != *open {
                                                                        p.model_menu_open = *open;
                                                                        cx.notify();
                                                                    }
                                                                });
                                                            })
                                                            .trigger(ModelPickerTrigger::new(
                                                                "chat-model-picker",
                                                                short_model_label,
                                                                full_model_label,
                                                            ))
                                                    .content(move |_, _, cx| {
                                                        let mut scroll_body = div()
                                                            .id("chat-model-scroll")
                                                            .v_flex()
                                                            .w_full()
                                                            .max_h(px(300.))
                                                            .overflow_y_scroll()
                                                            .p_1()
                                                            .gap_0p5();
                                                        if grouped.is_empty() {
                                                            scroll_body = scroll_body.child(
                                                                div()
                                                                    .px_2()
                                                                    .py_2()
                                                                    .text_xs()
                                                                    .text_color(cx.theme().muted_foreground)
                                                                    .child(rust_i18n::t!("chat.no_models").to_string()),
                                                            );
                                                        } else {
                                                            for (g_ix, (provider, items)) in grouped.iter().enumerate() {
                                                                scroll_body = scroll_body.child(
                                                                    div()
                                                                        .h_flex()
                                                                        .items_center()
                                                                        .justify_between()
                                                                        .px_2()
                                                                        .pt(if g_ix == 0 { px(4.) } else { px(8.) })
                                                                        .pb_1()
                                                                        .when(g_ix > 0, |d| {
                                                                            d.mt_1().border_t_1().border_color(cx.theme().border)
                                                                        })
                                                                        .child(
                                                                            div()
                                                                                .px_1p5()
                                                                                .py(px(1.))
                                                                                .rounded_sm()
                                                                                .bg(cx.theme().secondary)
                                                                                .border_1()
                                                                                .border_color(cx.theme().border)
                                                                                .text_size(px(10.))
                                                                                .font_semibold()
                                                                                .text_color(cx.theme().secondary_foreground)
                                                                                .child(provider.to_ascii_uppercase()),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .text_size(px(10.))
                                                                                .font_features(tabular_nums())
                                                                                .text_color(cx.theme().muted_foreground)
                                                                                .child(format!("{}", items.len())),
                                                                        ),
                                                                );
                                                                for (idx, choice) in items {
                                                                    let idx = *idx;
                                                                    let is_active = idx == active_idx;
                                                                    let entity = panel_for_select.clone();
                                                                    let model_name = choice.id.clone();
                                                                    scroll_body = scroll_body.child(
                                                                        div()
                                                                            .id(("chat-model-opt", idx))
                                                                            .h_flex()
                                                                            .w_full()
                                                                            .min_w_0()
                                                                            .items_center()
                                                                            .justify_between()
                                                                            .gap_2()
                                                                            .px_2()
                                                                            .py_1p5()
                                                                            .rounded_md()
                                                                            .cursor_pointer()
                                                                            .when(is_active, |d| d.bg(cx.theme().list_active))
                                                                            .hover(|s| s.bg(cx.theme().list_hover))
                                                                            .on_click(move |_, _, cx| {
                                                                                entity.update(cx, |p, cx| {
                                                                                    p.model_menu_open = false;
                                                                                    p.select_model(idx, cx);
                                                                                });
                                                                            })
                                                                            .child(
                                                                                div()
                                                                                    .flex_1()
                                                                                    .min_w_0()
                                                                                    .truncate()
                                                                                    .text_xs()
                                                                                    .when(is_active, |d| d.font_semibold())
                                                                                    .text_color(cx.theme().foreground)
                                                                                    .child(model_name),
                                                                            )
                                                                            .when(is_active, |d| {
                                                                                d.child(
                                                                                    Icon::new(IconName::Check)
                                                                                        .size_3()
                                                                                        .flex_shrink_0()
                                                                                        .text_color(cx.theme().foreground),
                                                                                )
                                                                            }),
                                                                    );
                                                                }
                                                            }
                                                        }
                                                        div()
                                                            .v_flex()
                                                            .w(px(272.))
                                                            .rounded_xl()
                                                            .overflow_hidden()
                                                            .bg(cx.theme().popover)
                                                            .child(
                                                                div()
                                                                    .h_flex()
                                                                    .items_center()
                                                                    .justify_between()
                                                                    .px_3()
                                                                    .py_2()
                                                                    .border_b_1()
                                                                    .border_color(cx.theme().border)
                                                                    .child(
                                                                        div()
                                                                            .text_xs()
                                                                            .font_semibold()
                                                                            .text_color(cx.theme().secondary_foreground)
                                                                            .child(rust_i18n::t!("chat.model").to_string()),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .px_2()
                                                                            .py(px(1.))
                                                                            .rounded_sm()
                                                                            .bg(cx.theme().secondary)
                                                                            .border_1()
                                                                            .border_color(cx.theme().border)
                                                                            .text_size(px(10.))
                                                                            .font_semibold()
                                                                            .text_color(cx.theme().foreground)
                                                                            .child(active_provider.clone()),
                                                                    ),
                                                            )
                                                            .child(scroll_body)
                                                    }),
                                                )
                                            })
                                            .child({
                                                let active_effort = self.effort_index;
                                                let panel_entity = cx.entity();
                                                div()
                                                    .flex_shrink_0()
                                                    .debug_selector(|| "chat-effort-picker".into())
                                                    .child(
                                                        Button::new("chat-effort-picker")
                                                            .label(effort_label)
                                                            .dropdown_caret(true)
                                                            .secondary()
                                                            .xsmall()
                                                            .px_2p5()
                                                            .rounded(ButtonRounded::Size(px(999.)))
                                                            .tooltip(rust_i18n::t!("chat.select_effort").to_string())
                                                            .dropdown_menu_with_anchor(
                                                                Anchor::BottomLeft,
                                                                move |mut menu, _, _| {
                                                                    for (idx, effort) in REASONING_EFFORTS.iter().enumerate() {
                                                                        let entity = panel_entity.clone();
                                                                        menu = menu.item(
                                                                            PopupMenuItem::new(*effort)
                                                                                .checked(idx == active_effort)
                                                                                .on_click(move |_, _, cx| {
                                                                                    entity.update(cx, |p, cx| {
                                                                                        p.select_effort(idx, cx);
                                                                                    });
                                                                                }),
                                                                        );
                                                                    }
                                                                    menu
                                                                },
                                                            ),
                                                    )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .flex_shrink_0()
                                            .child({
                                                let active_model_id = self
                                                    .model_choices
                                                    .get(self.model_index)
                                                    .map(|c| c.id.as_str())
                                                    .or_else(|| {
                                                        self.cached_default_model
                                                            .get("id")
                                                            .and_then(|v| v.as_str())
                                                    })
                                                    .unwrap_or("default");
                                                let limit = model_context_limit(active_model_id);
                                                let used = self.context_tokens;
                                                let inst = self.context_instructions_tokens;
                                                let tools = self.context_tools_tokens;
                                                let conv = self.context_conversation_tokens;
                                                let free = limit.saturating_sub(used);
                                                let pct = if limit > 0 {
                                                    ((used as f64 / limit as f64) * 100.0)
                                                        .clamp(0.0, 100.0)
                                                        .round() as u64
                                                } else {
                                                    0
                                                };
                                                let inst_frac = if limit > 0 {
                                                    (inst as f64 / limit as f64).clamp(0.0, 1.0)
                                                        as f32
                                                } else {
                                                    0.0
                                                };
                                                let tools_frac = if limit > 0 {
                                                    (tools as f64 / limit as f64)
                                                        .clamp(0.0, (1.0 - inst_frac) as f64)
                                                        as f32
                                                } else {
                                                    0.0
                                                };
                                                let conv_frac = if limit > 0 {
                                                    (conv as f64 / limit as f64)
                                                        .clamp(
                                                            0.0,
                                                            (1.0 - inst_frac - tools_frac) as f64,
                                                        )
                                                        as f32
                                                } else {
                                                    0.0
                                                };
                                                let panel_for_ctx = cx.entity().clone();
                                                let used_label = format_token_compact(used);
                                                let limit_label = format_token_compact(limit);
                                                let inst_label = format_token_compact(inst);
                                                let tools_label = format_token_compact(tools);
                                                let conv_label = format_token_compact(conv);
                                                let free_label = format_token_compact(free);
                                                let tooltip_text = format!(
                                                    "{} / {} tokens ({}%)",
                                                    used_label, limit_label, pct
                                                );
                                                Popover::new("chat-context-popover")
                                                    .anchor(Anchor::BottomRight)
                                                    .p_0()
                                                    .open(self.context_menu_open)
                                                    .on_open_change(move |open, _, cx| {
                                                        panel_for_ctx.update(cx, |p, cx| {
                                                            if p.context_menu_open != *open {
                                                                p.context_menu_open = *open;
                                                                cx.notify();
                                                            }
                                                        });
                                                    })
                                                    .trigger(ContextRingTrigger::new(
                                                        "chat-context-btn",
                                                        used,
                                                        limit,
                                                        pct,
                                                        tooltip_text,
                                                    ))
                                                    .content(move |_, _, cx| {
                                                        div()
                                                            .v_flex()
                                                            .w(px(280.))
                                                            .p_4()
                                                            .gap_3()
                                                            .rounded_xl()
                                                            .bg(cx.theme().popover)
                                                            .border_1()
                                                            .border_color(cx.theme().border)
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_semibold()
                                                                    .text_color(cx.theme().muted_foreground)
                                                                    .child(rust_i18n::t!("chat.context_window").to_string()),
                                                            )
                                                            .child(
                                                                div()
                                                                    .h_flex()
                                                                    .items_center()
                                                                    .justify_between()
                                                                    .text_xs()
                                                                    .font_features(tabular_nums())
                                                                    .child(
                                                                        div()
                                                                            .font_semibold()
                                                                            .text_color(cx.theme().foreground)
                                                                            .child(rust_i18n::t!("chat.pct_used", pct = pct).to_string()),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_color(cx.theme().muted_foreground)
                                                                            .child(
                                                                                rust_i18n::t!(
                                                                                    "chat.tokens_of",
                                                                                    used = used_label,
                                                                                    limit = limit_label
                                                                                )
                                                                                .to_string(),
                                                                            ),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .h_flex()
                                                                    .w_full()
                                                                    .h(px(6.))
                                                                    .rounded_full()
                                                                    .bg(cx.theme().background)
                                                                    .border_1()
                                                                    .border_color(cx.theme().border)
                                                                    .overflow_hidden()
                                                                    .when(inst_frac > 0.0, |d| {
                                                                        d.child(
                                                                            div()
                                                                                .h_full()
                                                                                .w(gpui_kit::relative(inst_frac))
                                                                                .bg(cx.theme().foreground),
                                                                        )
                                                                    })
                                                                    .when(tools_frac > 0.0, |d| {
                                                                        d.child(
                                                                            div()
                                                                                .h_full()
                                                                                .w(gpui_kit::relative(tools_frac))
                                                                                .bg(cx.theme().warning),
                                                                        )
                                                                    })
                                                                    .when(conv_frac > 0.0, |d| {
                                                                        d.child(
                                                                            div()
                                                                                .h_full()
                                                                                .w(gpui_kit::relative(conv_frac))
                                                                                .bg(cx.theme().muted_foreground),
                                                                        )
                                                                    }),
                                                            )
                                                            .child(
                                                                div()
                                                                    .v_flex()
                                                                    .gap_2()
                                                                    .text_xs()
                                                                    .font_features(tabular_nums())
                                                                    .child(
                                                                        div()
                                                                            .h_flex()
                                                                            .items_center()
                                                                            .justify_between()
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
                                                                                            .bg(cx.theme().foreground),
                                                                                    )
                                                                                    .child(
                                                                                        div()
                                                                                            .text_color(cx.theme().secondary_foreground)
                                                                                            .child(rust_i18n::t!("chat.instructions_only").to_string()),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .text_color(cx.theme().foreground)
                                                                                    .child(inst_label.clone()),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .h_flex()
                                                                            .items_center()
                                                                            .justify_between()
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
                                                                                            .bg(cx.theme().warning),
                                                                                    )
                                                                                    .child(
                                                                                        div()
                                                                                            .text_color(cx.theme().secondary_foreground)
                                                                                            .child(rust_i18n::t!("chat.tool_results").to_string()),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .text_color(cx.theme().foreground)
                                                                                    .child(tools_label.clone()),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .h_flex()
                                                                            .items_center()
                                                                            .justify_between()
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
                                                                                            .bg(cx.theme().muted_foreground),
                                                                                    )
                                                                                    .child(
                                                                                        div()
                                                                                            .text_color(cx.theme().secondary_foreground)
                                                                                            .child(rust_i18n::t!("chat.conversation").to_string()),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .text_color(cx.theme().foreground)
                                                                                    .child(conv_label.clone()),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .h_flex()
                                                                            .items_center()
                                                                            .justify_between()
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
                                                                                            .border_1()
                                                                                            .border_color(cx.theme().muted_foreground),
                                                                                    )
                                                                                    .child(
                                                                                        div()
                                                                                            .text_color(cx.theme().secondary_foreground)
                                                                                            .child(rust_i18n::t!("chat.free").to_string()),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .text_color(cx.theme().muted_foreground)
                                                                                    .child(free_label.clone()),
                                                                            ),
                                                                    ),
                                                            )
                                                    })
                                            })
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .debug_selector(|| "chat-send-btn".into())
                                                    .child({
                                                        let streaming = self.is_streaming;
                                                        Button::new("chat-send")
                                                            .icon(if streaming {
                                                                IconName::Square
                                                            } else {
                                                                IconName::ArrowUp
                                                            })
                                                            .primary()
                                                            .w(px(28.))
                                                            .h(px(28.))
                                                            .rounded(ButtonRounded::Size(px(999.)))
                                                            .tooltip(if streaming {
                                                                rust_i18n::t!("chat.stop_generation").to_string()
                                                            } else {
                                                                rust_i18n::t!("chat.send_message").to_string()
                                                            })
                                                            .on_click(cx.listener(move |p, _, window, cx| {
                                                                if p.is_streaming {
                                                                    p.abort_turn(cx);
                                                                } else {
                                                                    p.send_current_prompt(window, cx);
                                                                }
                                                            }))
                                                    }),
                                            ),
                                    ),
                            ),
                    ),
            )
            .when_some(self.preview_image.clone(), |this, (lb_name, lb_path)| {
                this.child(
                    div()
                        .id("chat-image-lightbox")
                        .absolute()
                        .inset_0()
                        .bg(cx.theme().overlay)
                        .v_flex()
                        .items_center()
                        .justify_center()
                        .p_4()
                        .on_click(cx.listener(|p, _, _, cx| {
                            p.preview_image = None;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("chat-image-lightbox-card")
                                .v_flex()
                                .max_w_full()
                                .max_h_full()
                                .rounded_xl()
                                .bg(cx.theme().popover)
                                .border_1()
                                .border_color(cx.theme().border)
                                .overflow_hidden()
                                .on_click(|_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .px_3()
                                        .py_2()
                                        .border_b_1()
                                        .border_color(cx.theme().border)
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(cx.theme().foreground)
                                                .truncate()
                                                .child(lb_name),
                                        )
                                        .child(
                                            Button::new("chat-lightbox-close")
                                                .icon(IconName::Close)
                                                .ghost()
                                                .xsmall()
                                                .on_click(cx.listener(|p, _, _, cx| {
                                                    p.preview_image = None;
                                                    cx.notify();
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .p_3()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            img(lb_path)
                                                .max_w(px(760.))
                                                .max_h(px(540.))
                                                .object_fit(ObjectFit::Contain)
                                                .rounded_md(),
                                        ),
                                ),
                        ),
                )
            })
    }
}

fn apply_streaming_delta(messages: &mut Vec<ChatMessageView>, delta: &str, is_reasoning: bool) {
    if let Some(last) = messages
        .last_mut()
        .filter(|m| m.role == ChatRole::Assistant && m.id == "streaming-assistant")
    {
        if is_reasoning {
            let mut buf = last
                .reasoning
                .as_ref()
                .map(|s| s.to_string())
                .unwrap_or_default();
            buf.push_str(delta);
            last.reasoning = Some(buf.into());
        } else {
            let mut buf = last.content.to_string();
            buf.push_str(delta);
            last.content = buf.into();
        }
        return;
    }
    messages.push(ChatMessageView {
        id: "streaming-assistant".to_string(),
        role: ChatRole::Assistant,
        content: if is_reasoning {
            SharedString::default()
        } else {
            delta.to_string().into()
        },
        reasoning: if is_reasoning {
            Some(delta.to_string().into())
        } else {
            None
        },
        steps: Vec::new(),
        files: Vec::new(),
        time_label: None,
        duration_ms: None,
    });
}

fn group_models_by_provider(
    choices: &[ModelChoice],
) -> Vec<(String, Vec<(usize, ModelChoice)>)> {
    let mut map: std::collections::BTreeMap<String, Vec<(usize, ModelChoice)>> =
        std::collections::BTreeMap::new();
    for (idx, choice) in choices.iter().enumerate() {
        let key = if choice.provider_id.trim().is_empty() {
            "other".to_string()
        } else {
            choice.provider_id.clone()
        };
        map.entry(key).or_default().push((idx, choice.clone()));
    }
    map.into_iter().collect()
}

fn popup_next_index(current: usize, total: usize, delta: isize) -> usize {
    if total == 0 {
        return 0;
    }
    let cur = current.min(total - 1) as isize;
    (cur + delta).rem_euclid(total as isize) as usize
}

fn slash_command_icon(name: &str) -> AssetIcon {
    match name.to_ascii_lowercase().as_str() {
        "thinking" => AssetIcon::Brain,
        "compact" => AssetIcon::Minimize2,
        "grill-me" => AssetIcon::Flame,
        "new" => AssetIcon::MessageSquarePlus,
        "search-section" => AssetIcon::FileSearch,
        "clear" => AssetIcon::Trash,
        "init" => AssetIcon::Sparkles,
        "review" => AssetIcon::GitPullRequest,
        _ => AssetIcon::Terminal,
    }
}

fn image_format_ext(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Svg => "svg",
        ImageFormat::Bmp => "bmp",
        _ => "png",
    }
}

fn parse_context_usage_buckets(val: &serde_json::Value) -> (u64, u64, u64, u64) {
    let root = val.get("data").unwrap_or(val);
    let total = root
        .get("totalTokens")
        .and_then(|n| n.as_u64())
        .unwrap_or(0);
    let Some(buckets) = root.get("buckets").and_then(|b| b.as_object()) else {
        return (total, 0, 0, total);
    };
    let read = |k: &str| buckets.get(k).and_then(|n| n.as_u64()).unwrap_or(0);
    let inst = read("system");
    let tools = read("files")
        + read("shell")
        + read("mcp")
        + read("skills")
        + read("tools_other");
    let conv = read("user") + read("assistant");
    let computed_total = if total > 0 { total } else { inst + tools + conv };
    (computed_total, inst, tools, conv)
}

fn model_context_limit(model_id: &str) -> u64 {
    let lower = model_id.to_ascii_lowercase();
    if lower.contains("gemini") {
        1_000_000
    } else if lower.contains("gpt-5") || lower.contains("gpt-4.1") || lower.contains("codex") {
        if lower.contains("mini") || lower.contains("nano") {
            128_000
        } else {
            256_000
        }
    } else if lower.contains("claude")
        || lower.contains("o1")
        || lower.contains("o3")
        || lower.contains("o4")
    {
        200_000
    } else {
        128_000
    }
}

fn format_token_compact(n: u64) -> String {
    if n >= 1_000_000 {
        let v = n as f64 / 1_000_000.0;
        if (v.fract()).abs() < 0.05 {
            format!("{:.0}M", v)
        } else {
            format!("{:.1}M", v)
        }
    } else if n >= 1_000 {
        let v = n as f64 / 1_000.0;
        if (v.fract()).abs() < 0.05 {
            format!("{:.0}K", v)
        } else {
            format!("{:.1}K", v)
        }
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::model::*;
    use serde_json::json;

    #[test]
    fn mention_and_slash_detectors_match_trailing_tokens() {
        assert_eq!(detect_at_mention_query("check @bud"), Some("bud".to_string()));
        assert_eq!(detect_at_mention_query("plain text"), None);
        assert_eq!(detect_slash_query("/rev"), Some("rev".to_string()));
        assert_eq!(detect_slash_query("/cmd extra"), None);
    }

    #[test]
    fn parse_ui_messages_and_questions_extract_fields_cleanly() {
        let msgs = parse_ui_messages(&[
            json!({ "id": "m1", "role": "user", "content": "hi" }),
            json!({
                "id": "m2",
                "role": "assistant",
                "content": "done",
                "reasoning": "checked docs",
                "executionSteps": [{ "label": "Read budget.xlsx", "status": "done" }]
            }),
        ]);
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, ChatRole::User);
        assert_eq!(msgs[1].steps.len(), 1);
        assert!(!msgs[1].steps[0].is_terminal());

        let term_msgs = parse_ui_messages(&[json!({
            "id": "m3",
            "role": "assistant",
            "content": "ok",
            "executionSteps": [{
                "label": "Ran python .arunika/scratch/read_rows3.py",
                "status": "completed",
                "toolName": "bash",
                "input": { "command": "python .arunika/scratch/read_rows3.py" },
                "output": "rows=42"
            }]
        })]);
        assert_eq!(term_msgs[0].steps.len(), 1);
        assert!(term_msgs[0].steps[0].is_terminal());
        assert_eq!(
            term_msgs[0].steps[0].command.as_deref(),
            Some("python .arunika/scratch/read_rows3.py")
        );
        assert_eq!(term_msgs[0].steps[0].output.as_deref(), Some("rows=42"));

        let qs = parse_pending_questions(&[json!({
            "id": "req_1",
            "questions": [{
                "header": "Target Sheet",
                "question": "Which sheet?",
                "options": [{ "label": "Summary" }, { "label": "Detail" }]
            }]
        })]);
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0].options.len(), 2);
    }

    #[test]
    fn context_usage_buckets_and_model_limits_compute_cleanly() {
        let payload = serde_json::json!({
            "totalTokens": 159_100,
            "buckets": {
                "system": 10_000,
                "files": 6_000,
                "shell": 5_600,
                "user": 37_500,
                "assistant": 100_000
            }
        });
        let (total, inst, tools, conv) = super::parse_context_usage_buckets(&payload);
        assert_eq!(total, 159_100);
        assert_eq!(inst, 10_000);
        assert_eq!(tools, 11_600);
        assert_eq!(conv, 137_500);
        assert_eq!(super::model_context_limit("claude-sonnet-4-6"), 200_000);
        assert_eq!(super::model_context_limit("gemini-3.8-pro-high"), 1_000_000);
        assert_eq!(super::model_context_limit("gpt-5.4"), 256_000);
        assert_eq!(super::model_context_limit("deepseek-r1"), 128_000);
        assert_eq!(super::format_token_compact(159_100), "159.1K");
        assert_eq!(super::format_token_compact(512_000), "512K");
        assert_eq!(super::format_token_compact(1_000_000), "1M");
        assert_eq!(super::format_token_compact(143), "143");
    }

    #[gpui_kit::test]
    async fn chat_composer_on_paste_handles_images_and_files(cx: &mut gpui_kit::TestAppContext) {
        use super::ChatPanel;
        use crate::engine_bridge::EngineBridge;
        use crate::theme::apply_arunika_theme;
        use gpui_kit::test::TestAppContextExt;
        use gpui_kit::{
            AppContext as _, Bounds, ClipboardEntry, ClipboardItem, ClipboardString,
            ExternalPaths, Image, ImageFormat, WindowBounds, WindowOptions, px, size,
        };

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_arunika_theme(cx);
        });

        let (handle, panel) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(640.), px(640.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| cx.new(|cx| ChatPanel::new(bridge.clone(), None, window, cx)),
                )
            })
            .await
            .expect("open chat window");

        let img = Image::from_bytes(ImageFormat::Png, vec![137, 80, 78, 71]);
        let img_item = ClipboardItem {
            entries: vec![ClipboardEntry::Image(img)],
        };
        let text_item = ClipboardItem {
            entries: vec![ClipboardEntry::String(ClipboardString::new("hello".into()))],
        };
        let file_item = ClipboardItem {
            entries: vec![ClipboardEntry::ExternalPaths(ExternalPaths(
                vec!["report.xlsx".into()].into(),
            ))],
        };

        let (took_text, took_img, took_file) = cx
            .update_window(handle.into(), |_, _, cx| {
                panel.update(cx, |p, cx| {
                    (
                        p.handle_paste_item(&text_item, cx),
                        p.handle_paste_item(&img_item, cx),
                        p.handle_paste_item(&file_item, cx),
                    )
                })
            })
            .unwrap();
        assert!(!took_text);
        assert!(took_img);
        assert!(took_file);

        cx.wait_for(
            handle.into(),
            std::time::Duration::from_secs(2),
            |_, cx| panel.read(cx).attached_files().len() == 2,
        )
        .await;

        let attached: Vec<(String, String)> = cx
            .update_window(handle.into(), |_, _, cx| {
                panel.read(cx).attached_files().to_vec()
            })
            .unwrap();
        assert!(attached.iter().any(|(n, _)| n == "report.xlsx"));
        let pasted = attached
            .iter()
            .find(|(n, _)| n.starts_with("pasted-image-") && n.ends_with(".png"))
            .expect("pasted image attachment");
        assert!(std::path::Path::new(&pasted.1).exists());
        let _ = std::fs::remove_file(&pasted.1);
    }

    #[gpui_kit::test]
    async fn chat_composer_ctrl_j_inserts_indent_spaces(cx: &mut gpui_kit::TestAppContext) {
        use super::ChatPanel;
        use crate::engine_bridge::EngineBridge;
        use crate::theme::apply_arunika_theme;
        use gpui_kit::{
            AppContext as _, Bounds, WindowBounds, WindowOptions, px, size,
        };

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_arunika_theme(cx);
        });

        let (handle, panel) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(640.), px(640.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| ChatPanel::new(bridge.clone(), None, window, cx))
                    },
                )
            })
            .await
            .expect("open chat window");

        cx.update_window(handle.into(), |_, window, cx| {
            panel.update(cx, |p, cx| {
                let composer = p.composer_entity();
                composer.update(cx, |state, cx| {
                    state.set_value("hello world", window, cx);
                    state.set_selected_range(5..5, cx);
                    state.focus(window, cx);
                });
            });
        })
        .unwrap();

        cx.simulate_keystrokes(handle.into(), "ctrl-j");

        let text = cx
            .update_window(handle.into(), |_, _, cx| {
                panel
                    .read(cx)
                    .composer_entity()
                    .read(cx)
                    .value()
                    .to_string()
            })
            .unwrap();
        assert_eq!(text, format!("hello{} world", " ".repeat(15)));
    }

    #[gpui_kit::test]
    async fn chat_composer_calc_replaces_in_place_on_eq_tab_and_enter(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::ChatPanel;
        use crate::engine_bridge::EngineBridge;
        use crate::theme::apply_arunika_theme;
        use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_arunika_theme(cx);
        });

        let (handle, panel) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(640.), px(640.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| ChatPanel::new(bridge.clone(), None, window, cx))
                    },
                )
            })
            .await
            .expect("open chat window");

        for (expr, key, expected, expected_cursor) in [
            ("150+20", "space", "170", 3usize),
            ("150 + 20", "space", "170", 3),
            ("150+20", "=", "170", 3),
            ("25*4", "tab", "100", 3),
            ("100-35", "enter", "65", 2),
            ("tolong hitung 100+50", "space", "tolong hitung 150", 17),
            ("tolong hitung 100+50", "=", "tolong hitung 150", 17),
            ("harga 10+20 rupiah", "tab", "harga 30 rupiah", 8),
        ] {
            cx.update_window(handle.into(), |_, window, cx| {
                panel.update(cx, |p, cx| {
                    let composer = p.composer_entity();
                    composer.update(cx, |state, cx| {
                        state.set_value(expr, window, cx);
                        let end = expr.len();
                        state.set_selected_range(end..end, cx);
                        state.focus(window, cx);
                    });
                });
            })
            .unwrap();

            cx.simulate_keystrokes(handle.into(), key);

            let (text, cursor, msg_count) = cx
                .update_window(handle.into(), |_, _, cx| {
                    let p = panel.read(cx);
                    let st = p.composer_entity().read(cx);
                    (
                        st.value().to_string(),
                        st.selected_range().end,
                        p.messages.len(),
                    )
                })
                .unwrap();
            assert_eq!(text, expected, "expr={expr} key={key}");
            assert_eq!(cursor, expected_cursor, "cursor for expr={expr} key={key}");
            assert_eq!(msg_count, 0, "calc must not push chat messages");
        }

        cx.update_window(handle.into(), |_, window, cx| {
            panel.update(cx, |p, cx| {
                p.composer_entity().update(cx, |state, cx| {
                    state.set_value("cek @lap", window, cx);
                    let end = "cek @lap".len();
                    state.set_selected_range(end..end, cx);
                });
                p.insert_suggestion("@laporan.xlsx", window, cx);
                let st = p.composer_entity().read(cx);
                let val = st.value().to_string();
                assert_eq!(val, "cek @laporan.xlsx ");
                assert_eq!(st.selected_range().end, val.len());
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn chat_composer_narrow_width_never_overlaps_controls(cx: &mut gpui_kit::TestAppContext) {
        use super::ChatPanel;
        use crate::engine_bridge::EngineBridge;
        use crate::theme::apply_arunika_theme;
        use gpui_kit::{AppContext as _, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
        });

        let window = cx.add_window(|window, cx| {
            let panel = cx.new(|cx| {
                let mut p = ChatPanel::new(bridge.clone(), None, window, cx);
                p.context_tokens = 25_000;
                p
            });
            gpui_kit::base::Root::new(panel, window, cx)
        });

        let mut vcx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        vcx.simulate_resize(size(px(230.), px(520.)));
        vcx.update(|window, cx| window.draw(cx).clear(cx));

        let model_b = vcx
            .debug_bounds("chat-model-picker")
            .expect("chat-model-picker bounds");
        let effort_b = vcx
            .debug_bounds("chat-effort-picker")
            .expect("chat-effort-picker bounds");
        let ctx_b = vcx
            .debug_bounds("chat-context-btn")
            .expect("chat-context-btn bounds");
        let send_b = vcx
            .debug_bounds("chat-send-btn")
            .expect("chat-send-btn bounds");

        assert!(
            model_b.right() <= effort_b.left(),
            "model {:?} overlaps effort {:?}",
            model_b,
            effort_b
        );
        assert!(
            effort_b.right() <= ctx_b.left(),
            "effort {:?} overlaps context ring {:?}",
            effort_b,
            ctx_b
        );
        assert!(
            ctx_b.right() <= send_b.left(),
            "context ring {:?} overlaps send {:?}",
            ctx_b,
            send_b
        );
        assert!(
            send_b.right() <= px(230.),
            "send button {:?} overflows 230px panel",
            send_b
        );
    }

    #[test]
    fn apply_streaming_delta_appends_text_and_reasoning_incrementally() {
        let mut msgs = Vec::new();
        super::apply_streaming_delta(&mut msgs, "Thinking...", true);
        super::apply_streaming_delta(&mut msgs, " done.", true);
        super::apply_streaming_delta(&mut msgs, "Halo", false);
        super::apply_streaming_delta(&mut msgs, " dunia!", false);
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].id, "streaming-assistant");
        assert_eq!(msgs[0].reasoning.as_deref(), Some("Thinking... done."));
        assert_eq!(msgs[0].content.as_ref(), "Halo dunia!");
    }

    #[test]
    fn dot_ring_loader_rotates_and_stays_within_bounds() {
        let a = super::dot_ring_dots(0.0);
        let b = super::dot_ring_dots(0.25);
        assert_eq!(a.len(), super::DOT_RING_ARMS * super::DOT_RING_DOTS_PER_ARM);
        for (dx, dy, r) in &a {
            assert!((dx * dx + dy * dy).sqrt() + r <= 1.0);
            assert!(*r > 0.0);
        }
        let moved = a
            .iter()
            .zip(b.iter())
            .any(|(l, r)| (l.0 - r.0).abs() > 0.01 || (l.1 - r.1).abs() > 0.01);
        assert!(moved);
    }

    #[test]
    fn popup_next_index_wraps_both_directions() {
        assert_eq!(super::popup_next_index(0, 0, 1), 0);
        assert_eq!(super::popup_next_index(0, 6, 1), 1);
        assert_eq!(super::popup_next_index(5, 6, 1), 0);
        assert_eq!(super::popup_next_index(0, 6, -1), 5);
        assert_eq!(super::popup_next_index(9, 6, 1), 0);
        assert_eq!(super::popup_next_index(3, 6, -1), 2);
    }
}
