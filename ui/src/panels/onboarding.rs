use crate::assets::arunika_logo;
use crate::engine_api::api::{CreateSessionOptions, SendPromptOptions};
use crate::engine_bridge::EngineBridge;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStep {
    Soul,
    User,
    Done,
}

#[derive(Debug, Clone)]
pub enum MemoryOnboardingEvent {
    Dismissed,
    Completed,
}

impl EventEmitter<MemoryOnboardingEvent> for MemoryOnboardingModal {}

pub fn resolve_onboarding_step(soul_used: usize, user_used: usize) -> OnboardingStep {
    if soul_used == 0 {
        OnboardingStep::Soul
    } else if user_used == 0 {
        OnboardingStep::User
    } else {
        OnboardingStep::Done
    }
}

pub fn should_show_onboarding(api_payload: &Value) -> (bool, bool, bool) {
    let soul_used = api_payload
        .pointer("/soul/usedChars")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let user_used = api_payload
        .pointer("/user/usedChars")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let soul_filled = soul_used > 0;
    let user_filled = user_used > 0;
    (
        resolve_onboarding_step(soul_used, user_used) != OnboardingStep::Done,
        soul_filled,
        user_filled,
    )
}

pub fn extract_tag_block(text: &str, tag: &str) -> Option<String> {
    let open = format!("[{}]", tag);
    let close = format!("[/{}]", tag);
    let start = text.find(&open)? + open.len();
    let rest = &text[start..];
    let end = rest.find(&close)?;
    let inner = rest[..end].trim();
    if inner.is_empty() {
        None
    } else {
        let one_line = inner.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(one_line.chars().take(230).collect())
    }
}

pub fn strip_onboarding_tags(text: &str) -> String {
    let mut out = text.to_string();
    for tag in ["SAVE_SOUL", "SAVE_USER"] {
        let open = format!("[{}]", tag);
        let close = format!("[/{}]", tag);
        while let (Some(s), Some(e_rel)) = (out.find(&open), out.find(&close)) {
            let e = e_rel + close.len();
            if e > s {
                out.replace_range(s..e, "");
            } else {
                break;
            }
        }
    }
    out.trim().to_string()
}

pub fn build_onboarding_prompt(
    is_first_turn: bool,
    soul_filled: bool,
    user_filled: bool,
    user_reply: &str,
) -> String {
    if !is_first_turn {
        return user_reply.to_string();
    }
    let need_soul = if soul_filled { "sudah terisi" } else { "BELUM terisi" };
    let need_user = if user_filled { "sudah terisi" } else { "BELUM terisi" };
    format!(
        "Kamu sedang memandu wawancara onboarding singkat khusus untuk mengisi SOUL.md ({}) dan USER.md ({}). \
Tanyakan maksimal 1 pertanyaan singkat per balasan dalam bahasa Indonesia yang ramah dan ringkas. \
Jangan membahas hal di luar preferensi gaya bicara/kepribadian Arunika (SOUL.md) dan profil/kebiasaan kerja user (USER.md). \
Saat informasi untuk file yang masih kosong sudah cukup jelas (maksimal 2-3 kali tanya jawab), akhiri balasan dengan kalimat penutup singkat dan sertakan tag tepat satu baris:\n\
[SAVE_SOUL]1 kalimat aturan gaya bicara & kepribadian Arunika[/SAVE_SOUL]\n\
[SAVE_USER]1 kalimat profil & preferensi kerja user[/SAVE_USER]\n\
(Hanya sertakan tag untuk file yang memang belum terisi.)\n\n\
Jawaban user:\n{}",
        need_soul, need_user, user_reply
    )
}

fn initial_greeting(soul_filled: bool, user_filled: bool) -> &'static str {
    if !soul_filled && !user_filled {
        "Hi! Before we start, I'd like to get to know you briefly so I can match your style. **What tone and personality would you like Arunika to have?** (e.g. concise & direct, warm & educational, or technical & thorough.)"
    } else if !soul_filled {
        "Hi! `USER.md` is already set — only `SOUL.md` is left. **What tone and personality would you like Arunika to have?**"
    } else {
        "Hi! `SOUL.md` is already set — only `USER.md` is left. **Tell me a little about yourself and how you work** so I can help you better!"
    }
}

fn quick_replies(soul_filled: bool, user_filled: bool) -> &'static [&'static str] {
    if !soul_filled {
        &[
            "Concise, direct, and straight to the point.",
            "Warm, patient, and explain step by step.",
            "Technical, thorough, always include verification.",
        ]
    } else if !user_filled {
        &[
            "Prefer bullet summaries and comparison tables.",
            "Document & spreadsheet work on Windows.",
            "Developer & technical researcher.",
        ]
    } else {
        &[]
    }
}

pub struct MemoryOnboardingModal {
    engine: EngineBridge,
    session_id: Option<String>,
    soul_filled: bool,
    user_filled: bool,
    sent_first_turn: bool,
    messages: Vec<(bool, SharedString)>,
    input: Entity<InputState>,
    busy: bool,
    error_text: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl MemoryOnboardingModal {
    pub fn new(
        engine: EngineBridge,
        soul_filled: bool,
        user_filled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Reply here or click a quick choice above...")
        });
        let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.send_reply(window, cx);
            }
        });
        Self {
            engine,
            session_id: None,
            soul_filled,
            user_filled,
            sent_first_turn: false,
            messages: vec![(false, initial_greeting(soul_filled, user_filled).into())],
            input,
            busy: false,
            error_text: None,
            _subscriptions: vec![sub],
        }
    }

    pub fn sync_state(
        &mut self,
        soul_filled: bool,
        user_filled: bool,
        cx: &mut Context<Self>,
    ) {
        self.soul_filled = soul_filled;
        self.user_filled = user_filled;
        cx.notify();
    }

    fn apply_preset(&mut self, preset: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| {
            s.set_value(preset, window, cx);
            s.focus(window, cx);
        });
        self.error_text = None;
        cx.notify();
    }

    fn send_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || (self.soul_filled && self.user_filled) {
            return;
        }
        let reply = self.input.read(cx).value().trim().to_string();
        if reply.is_empty() {
            self.error_text = Some("Type a short reply or click a quick choice above.".into());
            cx.notify();
            return;
        }
        self.input.update(cx, |s, cx| s.set_value("", window, cx));
        self.messages.push((true, reply.clone().into()));
        self.busy = true;
        self.error_text = None;

        let prompt_text =
            build_onboarding_prompt(!self.sent_first_turn, self.soul_filled, self.user_filled, &reply);
        self.sent_first_turn = true;
        let existing_sid = self.session_id.clone();
        let need_soul = !self.soul_filled;
        let need_user = !self.user_filled;
        let eng = self.engine.clone();
        let win_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            let eng_bg = eng.clone();
            let outcome = eng
                .spawn_bg(async move {
                    let sid = match existing_sid {
                        Some(id) => id,
                        None => {
                            let model = eng_bg.engine().default_model_ref();
                            let sess = eng_bg.engine().create_session(CreateSessionOptions {
                                title: Some("Onboarding SOUL & USER".to_string()),
                                model: Some(model),
                                ..Default::default()
                            });
                            sess["id"].as_str().unwrap_or("").to_string()
                        }
                    };
                    if sid.is_empty() {
                        return Err("Failed to create onboarding session.".to_string());
                    }
                    let prev_assistant_count = eng_bg
                        .engine()
                        .list_session_messages(&sid, true, false, 0, 50)
                        .data
                        .iter()
                        .filter(|m| m.get("role").and_then(|v| v.as_str()) == Some("assistant"))
                        .count();
                    let send_res = eng_bg
                        .engine()
                        .send_prompt(SendPromptOptions {
                            session_id: sid.clone(),
                            directory: None,
                            text: prompt_text,
                            agent: None,
                            files: None,
                        })
                        .await;
                    if let Err(e) = send_res {
                        return Err(e);
                    }
                    let mut assistant_text = String::new();
                    for _ in 0..90 {
                        let page = eng_bg.engine().list_session_messages(&sid, true, false, 0, 50);
                        let assistants: Vec<&Value> = page
                            .data
                            .iter()
                            .filter(|m| m.get("role").and_then(|v| v.as_str()) == Some("assistant"))
                            .collect();
                        if assistants.len() > prev_assistant_count {
                            if let Some(last) = assistants.last() {
                            let txt = last
                                .get("content")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            let err = last
                                .get("error")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            if !txt.is_empty() {
                                assistant_text = txt;
                                break;
                            }
                            if !err.is_empty() {
                                return Err(err);
                            }
                            }
                        }
                        #[cfg(feature = "engine")]
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                        #[cfg(not(feature = "engine"))]
                        break;
                    }
                    if assistant_text.is_empty() {
                        return Err("LLM did not respond. Make sure a provider is active or click Later.".to_string());
                    }
                    Ok((sid, assistant_text))
                })
                .await;

            let parsed = match outcome {
                Ok(Ok((sid, raw_text))) => {
                    let soul_save = if need_soul {
                        extract_tag_block(&raw_text, "SAVE_SOUL")
                    } else {
                        None
                    };
                    let user_save = if need_user {
                        extract_tag_block(&raw_text, "SAVE_USER")
                    } else {
                        None
                    };
                    let mut saved_soul = false;
                    let mut saved_user = false;
                    if let Some(s) = soul_save {
                        if let Ok(v) = eng
                            .dispatch_json(
                                "POST",
                                "/api/memory",
                                json!({ "action": "add", "target": "soul", "content": s }),
                            )
                            .await
                        {
                            saved_soul = v.get("ok").and_then(|x| x.as_bool()) != Some(false);
                        }
                    }
                    if let Some(u) = user_save {
                        if let Ok(v) = eng
                            .dispatch_json(
                                "POST",
                                "/api/memory",
                                json!({ "action": "add", "target": "user", "content": u }),
                            )
                            .await
                        {
                            saved_user = v.get("ok").and_then(|x| x.as_bool()) != Some(false);
                        }
                    }
                    let clean_text = strip_onboarding_tags(&raw_text);
                    Ok((sid, clean_text, saved_soul, saved_user))
                }
                Ok(Err(e)) => Err(e),
                Err(e) => Err(format!("{e:?}")),
            };

            _ = cx.update_window(win_handle, |_, _, cx| {
                _ = this.update(cx, |modal, cx| {
                    modal.busy = false;
                    match parsed {
                        Ok((sid, clean_text, saved_soul, saved_user)) => {
                            modal.session_id = Some(sid.clone());
                            if saved_soul {
                                modal.soul_filled = true;
                            }
                            if saved_user {
                                modal.user_filled = true;
                            }
                            let display = if clean_text.is_empty() {
                                "Terima kasih, preferensimu sudah dicatat!".to_string()
                            } else {
                                clean_text
                            };
                            modal.messages.push((false, display.into()));
                            if modal.soul_filled && modal.user_filled {
                                let del_eng = modal.engine.clone();
                                let del_sid = sid;
                                cx.spawn(async move |_, _| {
                                    let _ = del_eng
                                        .dispatch_json(
                                            "DELETE",
                                            &format!("/api/session/{}", del_sid),
                                            Value::Null,
                                        )
                                        .await;
                                })
                                .detach();
                                cx.emit(MemoryOnboardingEvent::Completed);
                            }
                        }
                        Err(err) => {
                            modal.error_text = Some(err.into());
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for MemoryOnboardingModal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let presets = quick_replies(self.soul_filled, self.user_filled);
        let step_badge = |label: &'static str, done: bool, cx: &mut Context<Self>| {
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .px_2p5()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(if done {
                    cx.theme().primary
                } else {
                    cx.theme().border
                })
                .bg(if done {
                    cx.theme().secondary
                } else {
                    cx.theme().background
                })
                .text_size(px(11.))
                .text_color(if done {
                    cx.theme().foreground
                } else {
                    cx.theme().muted_foreground
                })
                .child(if done {
                    Icon::new(IconName::CircleCheck).size_3()
                } else {
                    Icon::new(AssetIcon::Brain).size_3()
                })
                .child(label)
        };

        div()
            .id("memory-onboarding-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().overlay)
            .occlude()
            .child(
                div()
                    .id("memory-onboarding-card")
                    .v_flex()
                    .w(gpui_kit::relative(0.75))
                    .max_w(px(960.))
                    .h(gpui_kit::relative(0.75))
                    .p_5()
                    .gap_3p5()
                    .rounded_2xl()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .w(px(34.))
                                            .h(px(34.))
                                            .rounded_full()
                                            .bg(cx.theme().secondary)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                arunika_logo(px(16.))
                                                    .text_color(cx.theme().foreground),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .v_flex()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                                    .child("Meet Arunika (SOUL & USER)"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child("Quick one-time intro — closes automatically once saved"),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("onb-close-btn")
                                    .icon(Icon::new(IconName::Close).size_3p5())
                                    .ghost()
                                    .w(px(28.))
                                    .h(px(28.))
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .tooltip("Later")
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(MemoryOnboardingEvent::Dismissed);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(step_badge("SOUL.md", self.soul_filled, cx))
                            .child(step_badge("USER.md", self.user_filled, cx)),
                    )
                    .child(
                        div()
                            .id("onb-chat-scroll")
                            .v_flex()
                            .w_full()
                            .h(px(320.))
                            .overflow_y_scroll()
                            .gap_2()
                            .p_3()
                            .rounded_xl()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .children(self.messages.iter().enumerate().map(|(ix, (is_user, text))| {
                                div()
                                    .id(("onb-msg", ix))
                                    .w_full()
                                    .flex()
                                    .when(*is_user, |d| d.justify_end())
                                    .when(!*is_user, |d| d.justify_start())
                                    .child(
                                        div()
                                            .max_w(gpui_kit::relative(0.88))
                                            .px_3()
                                            .py_2()
                                            .rounded_xl()
                                            .bg(if *is_user {
                                                cx.theme().primary
                                            } else {
                                                cx.theme().secondary
                                            })
                                            .text_xs()
                                            .text_color(if *is_user {
                                                cx.theme().primary_foreground
                                            } else {
                                                cx.theme().foreground
                                            })
                                            .child(if *is_user {
                                                text.clone().into_any_element()
                                            } else {
                                                TextView::markdown(("onb-md", ix), text.clone())
                                                    .selectable(true)
                                                    .into_any_element()
                                            }),
                                    )
                            }))
                            .when(self.busy, |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Arunika is typing..."),
                                )
                            }),
                    )
                    .when(!presets.is_empty(), |this| {
                        this.child(
                            div()
                                .h_flex()
                                .flex_wrap()
                                .gap_1p5()
                                .children(presets.iter().enumerate().map(|(ix, &preset)| {
                                    Button::new(("onb-preset", ix))
                                        .label(preset)
                                        .secondary()
                                        .xsmall()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .on_click(cx.listener(move |modal, _, window, cx| {
                                            modal.apply_preset(preset, window, cx);
                                        }))
                                })),
                        )
                    })
                    .when_some(self.error_text.clone(), |this, err| {
                        this.child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().danger)
                                .child(err),
                        )
                    })
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .rounded(px(14.))
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(div().flex_1().min_w_0().child(Input::new(&self.input).appearance(false)))
                            .child(
                                Button::new("onb-send-btn")
                                    .icon(IconName::ArrowUp)
                                    .primary()
                                    .small()
                                    .w(px(32.))
                                    .h(px(32.))
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .tooltip("Send")
                                    .disabled(self.busy)
                                    .on_click(cx.listener(|modal, _, window, cx| {
                                        modal.send_reply(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .justify_end()
                            .child(
                                Button::new("onb-skip-btn")
                                    .label("Later (shows again next launch)")
                                    .ghost()
                                    .xsmall()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(MemoryOnboardingEvent::Dismissed);
                                    })),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_onboarding_step_and_visibility_from_api_payload() {
        assert_eq!(resolve_onboarding_step(0, 0), OnboardingStep::Soul);
        assert_eq!(resolve_onboarding_step(50, 0), OnboardingStep::User);
        assert_eq!(resolve_onboarding_step(0, 40), OnboardingStep::Soul);
        assert_eq!(resolve_onboarding_step(50, 40), OnboardingStep::Done);

        assert_eq!(
            should_show_onboarding(&json!({ "soul": { "usedChars": 0 }, "user": { "usedChars": 0 } })),
            (true, false, false)
        );
        assert_eq!(
            should_show_onboarding(&json!({ "soul": { "usedChars": 25 }, "user": { "usedChars": 0 } })),
            (true, true, false)
        );
        assert_eq!(
            should_show_onboarding(&json!({ "soul": { "usedChars": 25 }, "user": { "usedChars": 19 } })),
            (false, true, true)
        );
    }

    #[test]
    fn extracts_and_strips_save_tags_cleanly() {
        let raw = "Siap, sudah kuingat!\n[SAVE_SOUL]Ringkas dan tegas dalam bahasa Indonesia.[/SAVE_SOUL]\n[SAVE_USER]Developer Rust di Windows.[/SAVE_USER]";
        assert_eq!(
            extract_tag_block(raw, "SAVE_SOUL").as_deref(),
            Some("Ringkas dan tegas dalam bahasa Indonesia.")
        );
        assert_eq!(
            extract_tag_block(raw, "SAVE_USER").as_deref(),
            Some("Developer Rust di Windows.")
        );
        assert_eq!(strip_onboarding_tags(raw), "Siap, sudah kuingat!");
    }
}
