pub mod model;

use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    Context, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, uniform_list,
};
use model::{ChangeStatus, DocumentChangeItem, parse_workspace_diffs};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum SourceControlEvent {
    OpenDiff(DocumentChangeItem),
    CountChanged(usize),
    Reverted { path: String },
    Accepted { path: String },
    RequestOpenFolder,
}

pub struct SourceControlPanel {
    engine: EngineBridge,
    workspace_root: Option<String>,
    changes: Vec<DocumentChangeItem>,
    is_loading: bool,
    selected_path: Option<String>,
}

impl EventEmitter<SourceControlEvent> for SourceControlPanel {}

impl SourceControlPanel {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self {
            engine,
            workspace_root: workspace_root.clone(),
            changes: Vec::new(),
            is_loading: false,
            selected_path: None,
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
        self.selected_path = None;
        if root.is_some() {
            self.refresh(cx);
        } else {
            self.changes.clear();
            cx.emit(SourceControlEvent::CountChanged(0));
            cx.notify();
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        if root.trim().is_empty() {
            return;
        }
        self.is_loading = true;
        cx.notify();

        let eng = self.engine.clone();
        let rx = self.engine.spawn_blocking(move || {
            let raw = eng
                .engine()
                .compute_workspace_diffs(std::path::Path::new(&root));
            parse_workspace_diffs(&raw)
        });

        cx.spawn(async move |this, cx| {
            if let Ok(items) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    let count = items.len();
                    panel.changes = items;
                    panel.is_loading = false;
                    cx.emit(SourceControlEvent::CountChanged(count));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn revert_item(&mut self, item: DocumentChangeItem, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        let eng = self.engine.clone();
        let path = item.file_path.clone();
        let before = item.before_content.clone();
        let rx = self.engine.spawn_blocking(move || {
            eng.engine()
                .revert_workspace_file(PathBuf::from(&root).as_path(), &path, Some(&before))
        });

        cx.spawn(async move |this, cx| {
            if let Ok((rel_path, _)) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    cx.emit(SourceControlEvent::Reverted { path: rel_path });
                    panel.refresh(cx);
                });
            }
        })
        .detach();
    }

    pub fn accept_item(&mut self, item: DocumentChangeItem, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        let eng = self.engine.clone();
        let path = item.file_path.clone();
        let after = item.after_content.clone();
        let rx = self.engine.spawn_blocking(move || {
            eng.engine()
                .accept_workspace_file(PathBuf::from(&root).as_path(), &path, Some(&after))
        });

        cx.spawn(async move |this, cx| {
            if let Ok(rel_path) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    cx.emit(SourceControlEvent::Accepted { path: rel_path });
                    panel.refresh(cx);
                });
            }
        })
        .detach();
    }
}

impl Render for SourceControlPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_ws = self
            .workspace_root
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let count = self.changes.len();
        let count_label: SharedString = count.to_string().into();

        div()
            .id("source-control-panel")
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
                            .min_w_0()
                            .child(Icon::new(IconName::Network).size_3())
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child("Document Changes"),
                            ),
                    )
                    .child(
                        Button::new("sc-refresh")
                            .icon(IconName::RefreshCw)
                            .ghost()
                            .xsmall()
                            .tooltip("Refresh Changes")
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.refresh(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .h(px(28.))
                    .px_3()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(cx.theme().sidebar_border)
                    .bg(cx.theme().tab_bar)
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
                                    .child("Changes"),
                            )
                            .when(count > 0, |this| {
                                this.child(
                                    div()
                                        .px_1()
                                        .rounded_full()
                                        .bg(cx.theme().secondary)
                                        .text_size(px(11.))
                                        .font_features(tabular_nums())
                                        .child(count_label.clone()),
                                )
                            }),
                    )
                    .when(self.is_loading, |this| {
                        this.child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child("Scanning..."),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(!has_ws, |this| {
                        this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_4()
                                .gap_2()
                                .child(
                                    Icon::new(IconName::Folder)
                                        .size_6()
                                        .text_color(cx.theme().muted_foreground),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child("Pilih folder kerja"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Pilih folder proyek untuk memantau perubahan dokumen."),
                                )
                                .child(
                                    Button::new("sc-empty-open-folder")
                                        .label("Pilih Folder Kerja")
                                        .secondary()
                                        .small()
                                        .mt_1()
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(SourceControlEvent::RequestOpenFolder);
                                        })),
                                ),
                        )
                    })
                    .when(has_ws && count == 0, |this| {
                        this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_4()
                                .gap_2()
                                .child(
                                    Icon::new(IconName::Network)
                                        .size_6()
                                        .text_color(cx.theme().muted_foreground),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child("No changes detected"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child("All documents are up to date with disk."),
                                ),
                        )
                    })
                    .when(has_ws && count > 0, |this| {
                        this.child(
                            uniform_list(
                                "source-control-list",
                                count,
                                cx.processor(|panel, range: std::ops::Range<usize>, _, cx| {
                                    range
                                        .filter_map(|ix| {
                                            let item = panel.changes.get(ix)?.clone();
                                            let selected = panel.selected_path.as_deref()
                                                == Some(item.file_path.as_str());
                                            let is_new = item.status == ChangeStatus::New;
                                            let delta_text: SharedString = format!(
                                                "+{} -{}",
                                                item.added_count, item.deleted_count
                                            )
                                            .into();
                                            let item_open = item.clone();
                                            let item_rev = item.clone();
                                            let item_acc = item.clone();

                                            Some(
                                                div()
                                                    .id(("sc-row", ix))
                                                    .h(px(30.))
                                                    .px_2()
                                                    .h_flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_1()
                                                    .rounded_sm()
                                                    .cursor_pointer()
                                                    .when(selected, |d| d.bg(cx.theme().list_active))
                                                    .when(!selected, |d| {
                                                        d.hover(|s| s.bg(cx.theme().list_hover))
                                                    })
                                                    .on_click(cx.listener(move |p, _, _, cx| {
                                                        p.selected_path =
                                                            Some(item_open.file_path.clone());
                                                        cx.emit(SourceControlEvent::OpenDiff(
                                                            item_open.clone(),
                                                        ));
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        div()
                                                            .h_flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .min_w_0()
                                                            .flex_1()
                                                            .child(
                                                                Icon::new(IconName::FileText)
                                                                    .size_3(),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_medium()
                                                                    .text_color(
                                                                        cx.theme().foreground,
                                                                    )
                                                                    .truncate()
                                                                    .child(item.file_name.clone()),
                                                            )
                                                            .child(
                                                                div()
                                                                    .px_1()
                                                                    .rounded_sm()
                                                                    .text_size(px(11.))
                                                                    .font_semibold()
                                                                    .bg(if is_new {
                                                                        cx.theme().secondary
                                                                    } else {
                                                                        cx.theme().primary
                                                                    })
                                                                    .text_color(if is_new {
                                                                        cx.theme().foreground
                                                                    } else {
                                                                        cx.theme()
                                                                            .primary_foreground
                                                                    })
                                                                    .child(if is_new {
                                                                        "N"
                                                                    } else {
                                                                        "M"
                                                                    }),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .h_flex()
                                                            .items_center()
                                                            .gap_1()
                                                            .flex_shrink_0()
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.))
                                                                    .text_color(
                                                                        cx.theme().muted_foreground,
                                                                    )
                                                                    .font_features(tabular_nums())
                                                                    .child(delta_text),
                                                            )
                                                            .child(
                                                                Button::new(("sc-rev", ix))
                                                                    .icon(IconName::Undo2)
                                                                    .ghost()
                                                                    .xsmall()
                                                                    .tooltip("Discard Changes")
                                                                    .on_click(cx.listener(
                                                                        move |p, _, _, cx| {
                                                                            p.revert_item(
                                                                                item_rev.clone(),
                                                                                cx,
                                                                            );
                                                                        },
                                                                    )),
                                                            )
                                                            .child(
                                                                Button::new(("sc-acc", ix))
                                                                    .icon(IconName::Check)
                                                                    .ghost()
                                                                    .xsmall()
                                                                    .tooltip("Accept & Save Baseline")
                                                                    .on_click(cx.listener(
                                                                        move |p, _, _, cx| {
                                                                            p.accept_item(
                                                                                item_acc.clone(),
                                                                                cx,
                                                                            );
                                                                        },
                                                                    )),
                                                            ),
                                                    ),
                                            )
                                        })
                                        .collect()
                                }),
                            )
                            .size_full()
                            .p_1(),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::model::*;
    use serde_json::json;

    #[test]
    fn count_line_delta_computes_exact_additions_and_deletions() {
        assert_eq!(count_line_delta("", "a\nb\nc"), (3, 0));
        assert_eq!(count_line_delta("a\nb", ""), (0, 2));
        assert_eq!(count_line_delta("a\nb\nc", "a\nx\ny\nc"), (2, 1));
    }

    #[test]
    fn parse_workspace_diffs_maps_new_and_modified_items() {
        let raw = vec![
            json!({
                "path": "docs/new.md",
                "name": "new.md",
                "status": "new",
                "before": "",
                "after": "hello\nworld"
            }),
            json!({
                "path": "docs/notes.md",
                "name": "notes.md",
                "status": "modified",
                "before": "line 1\nline 2",
                "after": "line 1\nline 2 updated\nline 3"
            }),
        ];
        let parsed = parse_workspace_diffs(&raw);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].status, ChangeStatus::New);
        assert_eq!(parsed[0].added_count, 2);
        assert_eq!(parsed[1].status, ChangeStatus::Modified);
        assert_eq!(parsed[1].added_count, 2);
        assert_eq!(parsed[1].deleted_count, 1);
    }
}
