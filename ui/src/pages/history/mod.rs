pub mod model;

use crate::components::icon_pill_button;
use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::base::Disableable as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use model::{
    HistoryDateFilter, HistoryFilterTab, HistoryFlatRow, HistorySessionItem, classify_date_bucket,
    filter_and_group_sessions_with_date, now_unix_ms, parse_history_sessions,
};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub enum HistoryPageEvent {
    CloseRequested,
    OpenSession {
        session_id: String,
        directory: String,
    },
}

impl gpui_kit::EventEmitter<HistoryPageEvent> for HistoryPage {}

pub struct HistoryPage {
    engine: EngineBridge,
    sessions: Vec<HistorySessionItem>,
    filter_tab: HistoryFilterTab,
    date_filter: HistoryDateFilter,
    search_input: Entity<InputState>,
    search_query: String,
    collapsed_groups: HashSet<String>,
    pending_delete_id: Option<String>,
    editing_session_id: Option<String>,
    rename_input: Entity<InputState>,
    confirm_delete_all: bool,
    confirm_delete_empty: bool,
    deleting: bool,
    banner: Option<(bool, SharedString)>,
    _subscriptions: Vec<Subscription>,
}

impl HistoryPage {
    pub fn new(engine: EngineBridge, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("history.search_placeholder").to_string())
        });
        let rename_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("history.rename_placeholder").to_string())
        });
        let search_sub = cx.subscribe(&search_input, |this, state, event, cx| {
            if let InputEvent::Change = event {
                this.search_query = state.read(cx).value().to_string();
                cx.notify();
            }
        });
        let page = Self {
            engine,
            sessions: Vec::new(),
            filter_tab: HistoryFilterTab::All,
            date_filter: HistoryDateFilter::All,
            search_input,
            search_query: String::new(),
            collapsed_groups: HashSet::new(),
            pending_delete_id: None,
            editing_session_id: None,
            rename_input,
            confirm_delete_all: false,
            confirm_delete_empty: false,
            deleting: false,
            banner: None,
            _subscriptions: vec![search_sub],
        };
        page
    }

    pub fn refresh(&self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().list_sessions(None, 500));
        cx.spawn(async move |this, cx| {
            if let Ok(raw) = rx.await {
                let parsed = parse_history_sessions(&raw);
                let _ = this.update(cx, |page, cx| {
                    page.sessions = parsed;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn start_rename(
        &mut self,
        id: String,
        current_title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing_session_id = Some(id);
        self.pending_delete_id = None;
        self.rename_input.update(cx, |input, cx| {
            input.set_value(current_title, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn commit_rename(&mut self, id: String, cx: &mut Context<Self>) {
        let title = self.rename_input.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.editing_session_id = None;
            cx.notify();
            return;
        }
        let eng = self.engine.clone();
        let sid = id.clone();
        let next_title = title.clone();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().rename_session(&sid, &next_title));
        cx.spawn(async move |this, cx| {
            let res = rx.await;
            let _ = this.update(cx, |page, cx| {
                page.editing_session_id = None;
                match res {
                    Ok(Some(_)) => {
                        page.banner = Some((true, rust_i18n::t!("history.renamed_ok", title = title).to_string().into()));
                        page.refresh(cx);
                    }
                    _ => {
                        page.banner = Some((false, rust_i18n::t!("history.rename_fail").to_string().into()));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn fork_session(&mut self, id: String, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let sid = id.clone();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().fork_session(&sid, None));
        cx.spawn(async move |this, cx| {
            let res = rx.await;
            let _ = this.update(cx, |page, cx| match res {
                Ok(Some(forked)) => {
                    let fid = forked
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&id);
                    page.banner = Some((true, rust_i18n::t!("history.forked_ok", id = fid).to_string().into()));
                    page.refresh(cx);
                }
                _ => {
                    page.banner = Some((false, rust_i18n::t!("history.fork_fail").to_string().into()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn delete_session(&mut self, id: String, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let sid = id.clone();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().delete_session(&sid));
        cx.spawn(async move |this, cx| {
            let _ = rx.await;
            let _ = this.update(cx, |page, cx| {
                page.pending_delete_id = None;
                page.banner = Some((true, rust_i18n::t!("history.deleted_one", id = id).to_string().into()));
                page.refresh(cx);
            });
        })
        .detach();
    }

    fn delete_all_sessions(&mut self, cx: &mut Context<Self>) {
        if self.deleting {
            return;
        }
        self.deleting = true;
        cx.notify();
        let eng = self.engine.clone();
        let ids: Vec<String> = self.sessions.iter().map(|s| s.id.clone()).collect();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().delete_sessions(&ids));
        cx.spawn(async move |this, cx| {
            let removed = rx.await.unwrap_or(0);
            let _ = this.update(cx, |page, cx| {
                page.deleting = false;
                page.confirm_delete_all = false;
                page.confirm_delete_empty = false;
                page.banner = Some((true, rust_i18n::t!("history.deleted_many", count = removed).to_string().into()));
                page.refresh(cx);
            });
        })
        .detach();
    }

    fn delete_empty_sessions(&mut self, cx: &mut Context<Self>) {
        if self.deleting {
            return;
        }
        self.deleting = true;
        cx.notify();
        let eng = self.engine.clone();
        let ids: Vec<String> = self
            .sessions
            .iter()
            .filter(|s| s.message_count == 0)
            .map(|s| s.id.clone())
            .collect();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().delete_sessions(&ids));
        cx.spawn(async move |this, cx| {
            let removed = rx.await.unwrap_or(0);
            let _ = this.update(cx, |page, cx| {
                page.deleting = false;
                page.confirm_delete_empty = false;
                page.banner = Some((true, rust_i18n::t!("history.deleted_empty", count = removed).to_string().into()));
                page.refresh(cx);
            });
        })
        .detach();
    }
}

impl Render for HistoryPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let total_cnt = self.sessions.len();
        let active_cnt = self.sessions.iter().filter(|s| s.message_count > 0).count();
        let empty_cnt = total_cnt.saturating_sub(active_cnt);
        let now_ms = now_unix_ms();
        let mut date_counts = [0usize; 6];
        date_counts[0] = total_cnt;
        for s in &self.sessions {
            let idx = match classify_date_bucket(s.updated_ms, now_ms) {
                HistoryDateFilter::All => 0,
                HistoryDateFilter::Today => 1,
                HistoryDateFilter::Yesterday => 2,
                HistoryDateFilter::EarlierThisWeek => 3,
                HistoryDateFilter::EarlierThisMonth => 4,
                HistoryDateFilter::Older => 5,
            };
            date_counts[idx] += 1;
        }
        let editing_id = self.editing_session_id.clone();
        let rows = filter_and_group_sessions_with_date(
            &self.sessions,
            &self.search_query,
            self.filter_tab,
            self.date_filter,
            now_ms,
            &self.collapsed_groups,
        );
        let row_count = rows.len();
        let pending_del = self.pending_delete_id.clone();

        div()
            .v_flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background)
            .p_6()
            .child(
                div()
                    .v_flex()
                    .w_full()
                    .max_w(px(860.))
                    .mx_auto()
                    .flex_1()
                    .min_h_0()
                    .gap_4()
                    .child(
                        div()
                            .h_flex()
                            .items_start()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child(rust_i18n::t!("history.title").to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(rust_i18n::t!("history.subtitle").to_string()),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        icon_pill_button(
                                            "hist-refresh",
                                            IconName::RefreshCw,
                                            rust_i18n::t!("history.refresh").to_string(),
                                        )
                                            .w(px(36.))
                                            .h(px(36.))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.refresh(cx);
                                            })),
                                    )
                                    .when(total_cnt > 0 && !self.confirm_delete_all, |this| {
                                        this.child(
                                            Button::new("hist-delete-all-req")
                                                .icon(Icon::new(AssetIcon::Trash).xsmall())
                                                .label(rust_i18n::t!("history.delete_all_btn", count = total_cnt).to_string())
                                                .danger()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .h(px(36.))
                                                .px_4()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.confirm_delete_empty = false;
                                                    this.confirm_delete_all = true;
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .h(px(38.))
                            .px_4()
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
            .when(self.confirm_delete_all, |this| {
                this.child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_4()
                        .py_2p5()
                        .rounded_xl()
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().danger)
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(rust_i18n::t!("history.confirm_delete_all_msg", count = total_cnt).to_string()),
                        )
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .child(
                                    Button::new("hist-delete-all-cancel")
                                        .label(rust_i18n::t!("history.cancel").to_string())
                                        .ghost()
                                        .small()
                                        .disabled(self.deleting)
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3p5()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm_delete_all = false;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("hist-delete-all-confirm")
                                        .label(if self.deleting {
                                            rust_i18n::t!("history.deleting").to_string()
                                        } else {
                                            rust_i18n::t!("history.confirm_delete_all").to_string()
                                        })
                                        .danger()
                                        .small()
                                        .disabled(self.deleting)
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3p5()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.delete_all_sessions(cx);
                                        })),
                                ),
                        ),
                )
            })
            .when(self.confirm_delete_empty, |this| {
                this.child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_4()
                        .py_2p5()
                        .rounded_xl()
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().danger)
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(rust_i18n::t!("history.confirm_delete_empty_msg", count = empty_cnt).to_string()),
                        )
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .child(
                                    Button::new("hist-delete-empty-cancel")
                                        .label(rust_i18n::t!("history.cancel").to_string())
                                        .ghost()
                                        .small()
                                        .disabled(self.deleting)
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3p5()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm_delete_empty = false;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("hist-delete-empty-confirm")
                                        .label(if self.deleting {
                                            rust_i18n::t!("history.deleting").to_string()
                                        } else {
                                            rust_i18n::t!("history.confirm_delete_empty").to_string()
                                        })
                                        .danger()
                                        .small()
                                        .disabled(self.deleting)
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3p5()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.delete_empty_sessions(cx);
                                        })),
                                ),
                        ),
                )
            })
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
                            Button::new("hist-banner-close")
                                .icon(Icon::new(IconName::Close).xsmall())
                                .ghost()
                                .xsmall()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.banner = None;
                                    cx.notify();
                                })),
                        ),
                )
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
                            .gap_1()
                            .p_1p5()
                            .rounded_full()
                            .bg(cx.theme().sidebar)
                            .border_1()
                            .border_color(cx.theme().border)
                            .font_features(tabular_nums())
                            .children([
                                (
                                    "hist-tab-all",
                                    None,
                                    rust_i18n::t!("history.tab_all", count = total_cnt).to_string(),
                                    HistoryFilterTab::All,
                                ),
                                (
                                    "hist-tab-active",
                                    Some(AssetIcon::MessageSquare),
                                    rust_i18n::t!("history.tab_active", count = active_cnt).to_string(),
                                    HistoryFilterTab::Active,
                                ),
                                (
                                    "hist-tab-empty",
                                    None,
                                    rust_i18n::t!("history.tab_empty", count = empty_cnt).to_string(),
                                    HistoryFilterTab::Empty,
                                ),
                            ].into_iter().map(|(id, icon_opt, label, target)| {
                                let active = self.filter_tab == target;
                                div()
                                    .id(id)
                                    .h(px(32.))
                                    .px_4()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(if active {
                                        cx.theme().input
                                    } else {
                                        cx.theme().transparent
                                    })
                                    .when(active, |d| d.bg(cx.theme().secondary).font_semibold())
                                    .text_size(px(13.))
                                    .text_color(if active {
                                        cx.theme().foreground
                                    } else {
                                        cx.theme().secondary_foreground
                                    })
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.bg(cx.theme().list_hover)
                                            .text_color(cx.theme().foreground)
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.filter_tab = target;
                                        cx.notify();
                                    }))
                                    .when_some(icon_opt, |d, ic| d.child(Icon::new(ic).size_3p5()))
                                    .child(label)
                            })),
                    )
                    .when(
                        empty_cnt > 0 && !self.confirm_delete_empty && !self.confirm_delete_all,
                        |this| {
                            this.child(
                                Button::new("hist-delete-empty-req")
                                    .icon(Icon::new(AssetIcon::Trash).xsmall())
                                    .label(rust_i18n::t!("history.delete_empty_btn", count = empty_cnt).to_string())
                                    .secondary()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .h(px(34.))
                                    .px_4()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_delete_all = false;
                                        this.confirm_delete_empty = true;
                                        cx.notify();
                                    })),
                            )
                        },
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .mb_4()
                    .font_features(tabular_nums())
                    .children(
                        HistoryDateFilter::ALL_OPTIONS
                            .into_iter()
                            .enumerate()
                            .map(|(ix, target)| {
                                let active = self.date_filter == target;
                                let cnt = date_counts[ix];
                                div()
                                    .id(("hist-date-filter", ix))
                                    .h(px(26.))
                                    .px_3()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(if active {
                                        cx.theme().input
                                    } else {
                                        cx.theme().border
                                    })
                                    .bg(if active {
                                        cx.theme().secondary
                                    } else {
                                        cx.theme().sidebar
                                    })
                                    .when(active, |d| d.font_semibold())
                                    .text_size(px(12.))
                                    .text_color(if active {
                                        cx.theme().foreground
                                    } else {
                                        cx.theme().secondary_foreground
                                    })
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.bg(cx.theme().list_hover)
                                            .text_color(cx.theme().foreground)
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.date_filter = target;
                                        cx.notify();
                                    }))
                                    .child(format!("{} ({})", target.label(), cnt))
                            }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(row_count == 0, |this| {
                        this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("history.empty_title").to_string()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("history.empty_desc").to_string()),
                                ),
                        )
                    })
                    .when(row_count > 0, |this| {
                        let mut list = div()
                            .v_flex()
                            .w_full()
                            .gap_2()
                            .pb_6()
                            .pr_2();
                        for (idx, row) in rows.iter().enumerate() {
                            match row {
                                HistoryFlatRow::GroupHeader {
                                    label,
                                    count,
                                    collapsed,
                                } => {
                                    let grp = label.clone();
                                    list = list.child(
                                        div()
                                            .id(SharedString::from(format!("hist-grp-{}", idx)))
                                            .h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap_2()
                                            .px_1()
                                            .pt_2()
                                            .pb_1()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if !this.collapsed_groups.remove(&grp) {
                                                    this.collapsed_groups.insert(grp.clone());
                                                }
                                                cx.notify();
                                            }))
                                            .child(
                                                Icon::new(if *collapsed {
                                                    IconName::ChevronRight
                                                } else {
                                                    IconName::ChevronDown
                                                })
                                                .xsmall()
                                                .text_color(cx.theme().muted_foreground),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                                    .child(label.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .font_features(tabular_nums())
                                                    .child(format!("({})", count)),
                                            ),
                                    );
                                }
                                HistoryFlatRow::Session(sess) => {
                                    let sid_open = sess.id.clone();
                                    let dir_open = sess.directory.clone();
                                    let sid_ask = sess.id.clone();
                                    let sid_del = sess.id.clone();
                                    let sid_ren_start = sess.id.clone();
                                    let title_ren_start = sess.title.clone();
                                    let sid_ren_save = sess.id.clone();
                                    let sid_fork = sess.id.clone();
                                    let confirming = pending_del.as_deref() == Some(sess.id.as_str());
                                    let is_editing = editing_id.as_deref() == Some(sess.id.as_str());
                                    let folder_label = if sess.directory.is_empty() {
                                        rust_i18n::t!("history.no_folder").to_string()
                                    } else {
                                        std::path::Path::new(&sess.directory)
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or(&sess.directory)
                                            .to_string()
                                    };
                                    list = list.child(
                                        div()
                                            .id(SharedString::from(format!("hist-row-{}", sess.id)))
                                            .h_flex()
                                            .flex_shrink_0()
                                            .w_full()
                                            .items_center()
                                            .justify_between()
                                            .gap_4()
                                            .px_4()
                                            .py_3()
                                            .rounded_lg()
                                            .bg(cx.theme().sidebar)
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(cx.theme().list_hover))
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                cx.emit(HistoryPageEvent::OpenSession {
                                                    session_id: sid_open.clone(),
                                                    directory: dir_open.clone(),
                                                });
                                            }))
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .gap_3()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .w(px(34.))
                                                            .h(px(34.))
                                                            .flex_shrink_0()
                                                            .rounded_md()
                                                            .bg(cx.theme().secondary)
                                                            .border_1()
                                                            .border_color(cx.theme().border)
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .child(
                                                                Icon::new(AssetIcon::MessageSquare)
                                                                    .size_4()
                                                                    .text_color(cx.theme().secondary_foreground),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .v_flex()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .gap_1()
                                                            .child(if is_editing {
                                                                div()
                                                                    .h_flex()
                                                                    .items_center()
                                                                    .gap_2()
                                                                    .on_mouse_down(
                                                                        gpui_kit::MouseButton::Left,
                                                                        |_, _, cx| cx.stop_propagation(),
                                                                    )
                                                                    .child(
                                                                        div().flex_1().min_w_0().child(
                                                                            Input::new(&self.rename_input).xsmall(),
                                                                        ),
                                                                    )
                                                                    .child(
                                                                        Button::new(SharedString::from(format!(
                                                                            "hist-ren-save-{}",
                                                                            sess.id
                                                                        )))
                                                                        .label(rust_i18n::t!("history.save").to_string())
                                                                        .primary()
                                                                        .small()
                                                                        .rounded(ButtonRounded::Size(px(999.)))
                                                                        .px_3()
                                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                                            cx.stop_propagation();
                                                                            this.commit_rename(sid_ren_save.clone(), cx);
                                                                        })),
                                                                    )
                                                                    .child(
                                                                        Button::new(SharedString::from(format!(
                                                                            "hist-ren-cancel-{}",
                                                                            sess.id
                                                                        )))
                                                                        .label(rust_i18n::t!("history.cancel").to_string())
                                                                        .ghost()
                                                                        .small()
                                                                        .rounded(ButtonRounded::Size(px(999.)))
                                                                        .px_3()
                                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                                            cx.stop_propagation();
                                                                            this.editing_session_id = None;
                                                                            cx.notify();
                                                                        })),
                                                                    )
                                                                    .into_any_element()
                                                            } else {
                                                                div()
                                                                    .text_sm()
                                                                    .font_semibold()
                                                                    .text_color(cx.theme().foreground)
                                                                    .truncate()
                                                                    .child(sess.title.clone())
                                                                    .into_any_element()
                                                            })
                                                            .child(
                                                                div()
                                                                    .h_flex()
                                                                    .items_center()
                                                                    .gap_2()
                                                                    .text_size(px(11.))
                                                                    .text_color(cx.theme().muted_foreground)
                                                                    .child(
                                                                        div()
                                                                            .h_flex()
                                                                            .items_center()
                                                                            .gap_1()
                                                                            .child(Icon::new(IconName::Folder).size_3())
                                                                            .child(div().truncate().child(folder_label)),
                                                                    ),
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
                                                            .px_2()
                                                            .py(px(2.))
                                                            .rounded_full()
                                                            .bg(cx.theme().secondary)
                                                            .border_1()
                                                            .border_color(cx.theme().border)
                                                            .text_size(px(11.))
                                                            .font_medium()
                                                            .text_color(cx.theme().foreground)
                                                            .font_features(tabular_nums())
                                                            .child(rust_i18n::t!("history.msgs_count", count = sess.message_count).to_string()),
                                                    )
                                                    .when(!confirming && !is_editing, |this| {
                                                        this.child(
                                                            Button::new(SharedString::from(format!(
                                                                "hist-ren-{}",
                                                                sess.id
                                                            )))
                                                            .icon(Icon::new(AssetIcon::Pencil).xsmall())
                                                            .ghost()
                                                            .small()
                                                            .rounded(ButtonRounded::Size(px(999.)))
                                                            .tooltip(rust_i18n::t!("history.rename_session").to_string())
                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                cx.stop_propagation();
                                                                this.start_rename(
                                                                    sid_ren_start.clone(),
                                                                    title_ren_start.clone(),
                                                                    window,
                                                                    cx,
                                                                );
                                                            })),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(format!(
                                                                "hist-fork-{}",
                                                                sess.id
                                                            )))
                                                            .icon(Icon::new(AssetIcon::GitFork).xsmall())
                                                            .ghost()
                                                            .small()
                                                            .rounded(ButtonRounded::Size(px(999.)))
                                                            .tooltip(rust_i18n::t!("history.fork_session").to_string())
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.fork_session(sid_fork.clone(), cx);
                                                            })),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(format!(
                                                                "hist-del-ask-{}",
                                                                sess.id
                                                            )))
                                                            .icon(Icon::new(AssetIcon::Trash).xsmall())
                                                            .ghost()
                                                            .small()
                                                            .rounded(ButtonRounded::Size(px(999.)))
                                                            .tooltip(rust_i18n::t!("history.delete_session").to_string())
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.pending_delete_id = Some(sid_ask.clone());
                                                                cx.notify();
                                                            })),
                                                        )
                                                    })
                                                    .when(confirming, |this| {
                                                        this.child(
                                                            Button::new(SharedString::from(format!(
                                                                "hist-del-ok-{}",
                                                                sess.id
                                                            )))
                                                            .label(rust_i18n::t!("history.confirm").to_string())
                                                            .danger()
                                                            .small()
                                                            .rounded(ButtonRounded::Size(px(999.)))
                                                            .px_3()
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.delete_session(sid_del.clone(), cx);
                                                            })),
                                                        )
                                                    }),
                                            ),
                                    );
                                }
                            }
                        }
                        this.child(div().size_full().child(list).overflow_y_scrollbar())
                    }),
                ),
            )
    }
}

#[cfg(all(test, feature = "engine", not(feature = "no-engine")))]
mod tests {
    use super::HistoryPage;
    use crate::engine_bridge::EngineBridge;
    use crate::theme::apply_arunika_theme;
    use arunika_engine::api::CreateSessionOptions;
    use gpui_kit::test::{TestAppContextExt, TestWindowExt};
    use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};
    use serde_json::json;

    #[gpui_kit::test]
    async fn confirm_delete_empty_button_clicks_and_removes_empty_sessions(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        let mut empty_ids = Vec::new();
        for i in 0..3 {
            let s = bridge.engine().create_session(CreateSessionOptions {
                title: Some(format!("Empty {i}")),
                ..Default::default()
            });
            empty_ids.push(s["id"].as_str().unwrap().to_string());
        }
        let active = bridge.engine().create_session(CreateSessionOptions {
            title: Some("Active".to_string()),
            ..Default::default()
        });
        let active_id = active["id"].as_str().unwrap().to_string();
        bridge.engine().session_state.with_store(|store| {
            store.messages.insert(
                active_id.clone(),
                vec![json!({
                    "info": { "id": "msg_1", "role": "user", "sessionID": active_id },
                    "parts": [{ "type": "text", "text": "hello" }]
                })],
            );
        });

        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
        });

        let (handle, page) = cx
            .update(|cx| {
                let b = bridge.clone();
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1024.), px(720.)),
                        ))),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| {
                            let p = HistoryPage::new(b, window, cx);
                            p.refresh(cx);
                            p
                        })
                    },
                )
            })
            .await
            .expect("open history window");

        cx.wait_for(
            handle.into(),
            std::time::Duration::from_secs(2),
            |_, cx| page.read(cx).sessions.len() == 4,
        )
        .await;

        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("hist-delete-empty-req", cx);
            window.render_frame(cx);
            assert!(page.read(cx).confirm_delete_empty);
            window.click("hist-delete-empty-confirm", cx);
        })
        .unwrap();

        cx.wait_for(
            handle.into(),
            std::time::Duration::from_secs(2),
            |_, cx| {
                !page.read(cx).confirm_delete_empty
                    && !page.read(cx).deleting
                    && page.read(cx).sessions.len() == 1
            },
        )
        .await;

        for id in &empty_ids {
            assert!(bridge.engine().get_session(id).is_none());
        }
        assert!(bridge.engine().get_session(&active_id).is_some());
    }
}
