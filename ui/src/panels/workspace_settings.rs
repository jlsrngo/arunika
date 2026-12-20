use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    Context, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum WorkspaceSettingsEvent {
    CloseRequested,
}

impl EventEmitter<WorkspaceSettingsEvent> for WorkspaceSettingsModal {}

pub struct WorkspaceSettingsModal {
    workspace_dir: String,
    busy_turn_mode: String,
    status_message: Option<SharedString>,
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
    pub fn new(workspace_dir: String, _cx: &mut Context<Self>) -> Self {
        let busy_turn_mode = load_busy_turn_mode(&workspace_dir);
        Self {
            workspace_dir,
            busy_turn_mode,
            status_message: None,
        }
    }

    fn select_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.busy_turn_mode = mode.to_string();
        match save_busy_turn_mode(&self.workspace_dir, mode) {
            Ok(()) => {
                self.status_message = Some("Saved to arunika.json".into());
            }
            Err(e) => {
                self.status_message = Some(format!("Failed to save: {}", e).into());
            }
        }
        cx.notify();
    }
}

impl Render for WorkspaceSettingsModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws_label: SharedString = if self.workspace_dir.trim().is_empty() {
            "No workspace folder open".into()
        } else {
            self.workspace_dir.clone().into()
        };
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
            .id("workspace-settings-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui_kit::hsla(0., 0., 0., 0.55))
            .on_click(cx.listener(|_, _, _, cx| {
                cx.emit(WorkspaceSettingsEvent::CloseRequested);
            }))
            .child(
                div()
                    .id("workspace-settings-card")
                    .v_flex()
                    .w(px(460.))
                    .gap_4()
                    .p_5()
                    .rounded(px(12.))
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child("Workspace Settings"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(ws_label),
                                    ),
                            )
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
                    .child(
                        div()
                            .v_flex()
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
                            })),
                    )
                    .when_some(self.status_message.clone(), |this, msg| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(msg),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_and_load_busy_turn_mode_preserves_other_keys() {
        let dir = std::env::temp_dir().join(format!("arunika_ws_settings_ui_{}", std::process::id()));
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
