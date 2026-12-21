pub mod model;

use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    Context, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, uniform_list,
};
use model::{
    ChangeStatus, DiffTruncationMeta, DocumentChangeItem, format_truncation_banner,
    merge_disk_and_unsaved_changes, normalize_diff_path, parse_workspace_diffs,
};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum SourceControlEvent {
    OpenDiff(DocumentChangeItem),
    CountChanged(usize),
    Reverted { path: String },
    Accepted { path: String },
    DiscardUnsaved { path: String },
    AcceptUnsaved { path: String },
    RequestOpenFolder,
    RequestClosePanel,
}

pub struct SourceControlPanel {
    engine: EngineBridge,
    workspace_root: Option<String>,
    disk_changes: Vec<DocumentChangeItem>,
    unsaved_drafts: Vec<DocumentChangeItem>,
    changes: Vec<DocumentChangeItem>,
    truncation: DiffTruncationMeta,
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
            disk_changes: Vec::new(),
            unsaved_drafts: Vec::new(),
            changes: Vec::new(),
            truncation: DiffTruncationMeta::default(),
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
            self.disk_changes.clear();
            self.truncation = DiffTruncationMeta::default();
            self.rebuild_changes(cx);
        }
    }

    pub fn set_unsaved_drafts(
        &mut self,
        drafts: Vec<DocumentChangeItem>,
        cx: &mut Context<Self>,
    ) {
        self.unsaved_drafts = drafts;
        self.rebuild_changes(cx);
    }

    pub fn has_disk_change(&self, path: &str) -> bool {
        let key = normalize_diff_path(path);
        self.disk_changes
            .iter()
            .any(|item| normalize_diff_path(&item.file_path) == key)
    }

    fn rebuild_changes(&mut self, cx: &mut Context<Self>) {
        let prev_count = self.changes.len();
        self.changes = merge_disk_and_unsaved_changes(&self.disk_changes, &self.unsaved_drafts);
        let next_count = self.changes.len();
        if prev_count != next_count {
            cx.emit(SourceControlEvent::CountChanged(next_count));
        }
        cx.notify();
    }

    pub fn truncation(&self) -> &DiffTruncationMeta {
        &self.truncation
    }

    pub fn truncation_banner_text(&self) -> Option<(String, String)> {
        format_truncation_banner(&self.truncation)
    }

    pub fn is_loading(&self) -> bool {
        self.is_loading
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            self.disk_changes.clear();
            self.truncation = DiffTruncationMeta::default();
            self.is_loading = false;
            self.rebuild_changes(cx);
            return;
        };
        if root.trim().is_empty() {
            self.disk_changes.clear();
            self.truncation = DiffTruncationMeta::default();
            self.is_loading = false;
            self.rebuild_changes(cx);
            return;
        }
        self.is_loading = true;
        cx.notify();

        let eng = self.engine.clone();
        let rx = self.engine.spawn_blocking(move || {
            let report = eng
                .engine()
                .compute_workspace_diffs(std::path::Path::new(&root));
            let items = parse_workspace_diffs(&report.items);
            let meta = DiffTruncationMeta {
                truncated: report.truncated,
                skipped_large: report.skipped_large,
                skipped_over_cap: report.skipped_over_cap,
                scanned_files: report.scanned_files,
                max_files: report.max_files,
                max_file_bytes: report.max_file_bytes,
                reason: report.reason,
            };
            (items, meta)
        });

        cx.spawn(async move |this, cx| {
            if let Ok((items, meta)) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    panel.disk_changes = items;
                    panel.truncation = meta;
                    panel.is_loading = false;
                    panel.rebuild_changes(cx);
                });
            }
        })
        .detach();
    }

    pub fn revert_item(&mut self, item: DocumentChangeItem, cx: &mut Context<Self>) {
        if item.is_unsaved {
            cx.emit(SourceControlEvent::DiscardUnsaved {
                path: item.file_path.clone(),
            });
            if !self.has_disk_change(&item.file_path) {
                return;
            }
        }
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
        if item.is_unsaved {
            cx.emit(SourceControlEvent::AcceptUnsaved {
                path: item.file_path.clone(),
            });
            return;
        }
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
        let banner = if has_ws {
            format_truncation_banner(&self.truncation)
        } else {
            None
        };
        let has_banner = banner.is_some();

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
                            .child(Icon::new(AssetIcon::GitPullRequest).size_3())
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(rust_i18n::t!("workspace.source_control.title").to_string()),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("sc-refresh")
                                    .icon(IconName::RefreshCw)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("workspace.source_control.refresh").to_string())
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.refresh(cx);
                                    })),
                            )
                            .child(
                                Button::new("sc-close-panel")
                                    .icon(IconName::PanelLeftClose)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("workspace.source_control.hide_panel").to_string())
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(SourceControlEvent::RequestClosePanel);
                                    })),
                            ),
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
                                    .child(rust_i18n::t!("workspace.source_control.changes").to_string()),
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
                                .child(rust_i18n::t!("workspace.source_control.scanning").to_string()),
                        )
                    }),
            )
            .when_some(banner, |this, (headline, suggestion)| {
                let headline_str: SharedString = headline.into();
                let suggestion_str: SharedString = suggestion.into();
                this.child(
                    div()
                        .id("sc-truncation-banner")
                        .debug_selector(|| "sc-truncation-banner".into())
                        .v_flex()
                        .px_3()
                        .py_2()
                        .gap_1()
                        .border_b_1()
                        .border_color(cx.theme().warning)
                        .bg(cx.theme().secondary)
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Icon::new(IconName::CircleAlert)
                                        .size_3()
                                        .text_color(cx.theme().warning),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .font_features(tabular_nums())
                                        .child(headline_str),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(suggestion_str),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(!has_ws, |this| {
                        this.child(
                            div()
                                .id("sc-workspace-not-set")
                                .debug_selector(|| "sc-workspace-not-set".into())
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
                                        .w_full()
                                        .text_xs()
                                        .font_semibold()
                                        .text_center()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("workspace.source_control.empty_title").to_string()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .text_size(px(11.))
                                        .text_center()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("workspace.source_control.empty_desc").to_string()),
                                )
                                .child(
                                    Button::new("sc-empty-open-folder")
                                        .label(rust_i18n::t!("workspace.source_control.open_folder").to_string())
                                        .secondary()
                                        .small()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3p5()
                                        .mt_1()
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(SourceControlEvent::RequestOpenFolder);
                                        })),
                                ),
                        )
                    })
                    .when(has_ws && count == 0 && !has_banner, |this| {
                        this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_4()
                                .gap_2()
                                .child(
                                    Icon::new(AssetIcon::GitPullRequest)
                                        .size_6()
                                        .text_color(cx.theme().muted_foreground),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("workspace.source_control.no_changes_title").to_string()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("workspace.source_control.no_changes_desc").to_string()),
                                ),
                        )
                    })
                    .when(has_ws && count == 0 && has_banner, |this| {
                        this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_4()
                                .gap_2()
                                .child(
                                    Icon::new(IconName::CircleAlert)
                                        .size_6()
                                        .text_color(cx.theme().warning),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("workspace.source_control.no_changes_limit_title").to_string()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("workspace.source_control.no_changes_limit_desc").to_string()),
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
                                            let badge_bg = match item.status {
                                                ChangeStatus::New => cx.theme().secondary,
                                                ChangeStatus::Modified => cx.theme().primary,
                                                ChangeStatus::Deleted => cx.theme().danger,
                                            };
                                            let badge_fg = match item.status {
                                                ChangeStatus::New => cx.theme().foreground,
                                                ChangeStatus::Modified => {
                                                    cx.theme().primary_foreground
                                                }
                                                ChangeStatus::Deleted => {
                                                    cx.theme().danger_foreground
                                                }
                                            };
                                            let badge_label = match item.status {
                                                ChangeStatus::New => "N",
                                                ChangeStatus::Modified => "M",
                                                ChangeStatus::Deleted => "D",
                                            };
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
                                                                crate::assets::file_icon(
                                                                    item.file_name.as_ref(),
                                                                    "",
                                                                    cx.theme().muted_foreground,
                                                                )
                                                                .size_3()
                                                                .flex_shrink_0(),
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
                                                                    .bg(badge_bg)
                                                                    .text_color(badge_fg)
                                                                    .child(badge_label),
                                                            )
                                                            .when(item.is_unsaved, |row| {
                                                                row.child(
                                                                    div()
                                                                        .text_size(px(11.))
                                                                        .font_semibold()
                                                                        .text_color(cx.theme().warning)
                                                                        .child("•"),
                                                                )
                                                            }),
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
                                                                    .tooltip(rust_i18n::t!("workspace.source_control.discard").to_string())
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
                                                                    .tooltip(rust_i18n::t!("workspace.source_control.accept").to_string())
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
            json!({
                "path": "docs/old.md",
                "name": "old.md",
                "status": "deleted",
                "before": "removed line",
                "after": ""
            }),
        ];
        let parsed = parse_workspace_diffs(&raw);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].status, ChangeStatus::New);
        assert_eq!(parsed[0].added_count, 2);
        assert_eq!(parsed[1].status, ChangeStatus::Modified);
        assert_eq!(parsed[1].added_count, 2);
        assert_eq!(parsed[1].deleted_count, 1);
        assert_eq!(parsed[2].status, ChangeStatus::Deleted);
        assert_eq!(parsed[2].deleted_count, 1);
    }

    #[test]
    fn format_truncation_banner_renders_counts_and_suggestion() {
        let meta = DiffTruncationMeta {
            truncated: true,
            skipped_large: 2,
            skipped_over_cap: 200,
            scanned_files: 500,
            max_files: 500,
            max_file_bytes: 10 * 1024 * 1024,
            reason: Some("max_files_and_file_size_exceeded".to_string()),
        };
        let (headline, suggestion) =
            format_truncation_banner(&meta).expect("truncation banner expected");
        assert!(headline.contains("500"));
        assert!(headline.contains("≥700"));
        assert!(headline.contains("2 files > 10 MB skipped"));
        assert!(suggestion.contains("git repository"));
    }

    #[test]
    fn merge_disk_and_unsaved_changes_surfaces_unsaved_and_overrides_disk() {
        let disk = vec![DocumentChangeItem {
            file_path: "docs/agent.txt".to_string(),
            file_name: "agent.txt".into(),
            before_content: "base".to_string(),
            after_content: "agent edit".to_string(),
            added_count: 1,
            deleted_count: 1,
            status: ChangeStatus::Modified,
            grid_diff: None,
            is_unsaved: false,
        }];
        let unsaved = vec![
            DocumentChangeItem {
                file_path: "docs\\agent.txt".to_string(),
                file_name: "agent.txt".into(),
                before_content: "agent edit".to_string(),
                after_content: "user draft\nline 2".to_string(),
                added_count: 2,
                deleted_count: 1,
                status: ChangeStatus::Modified,
                grid_diff: None,
                is_unsaved: true,
            },
            DocumentChangeItem {
                file_path: "LAPORAN-HARIAN.txt".to_string(),
                file_name: "LAPORAN-HARIAN.txt".into(),
                before_content: "line 1".to_string(),
                after_content: "line 1\nline 2".to_string(),
                added_count: 1,
                deleted_count: 0,
                status: ChangeStatus::Modified,
                grid_diff: None,
                is_unsaved: true,
            },
        ];
        let merged = merge_disk_and_unsaved_changes(&disk, &unsaved);
        assert_eq!(merged.len(), 2);
        assert!(merged[0].is_unsaved);
        assert_eq!(merged[0].before_content, "base");
        assert_eq!(merged[0].after_content, "user draft\nline 2");
        assert_eq!(merged[1].file_path, "LAPORAN-HARIAN.txt");
        assert!(merged[1].is_unsaved);
        assert_eq!(merged[1].added_count, 1);
    }
}
