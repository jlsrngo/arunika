use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use arunika_grid::{CellRef, GridEngine, GridValue, col_to_letters, import_xlsx_bytes};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    uniform_list,
};
use std::ops::Range;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct LoadedSheet {
    pub name: String,
    pub rows: u32,
    pub cols: u32,
    pub headers: Vec<String>,
    pub cells: Vec<Vec<(String, bool, bool)>>,
    pub formulas: Vec<(CellRef, String)>,
}

pub struct GridViewer {
    engine: EngineBridge,
    file_path: String,
    title: SharedString,
    sheets: Vec<LoadedSheet>,
    active_sheet: usize,
    selected_cell: Option<(u32, u32)>,
    col_offset: usize,
    loading: bool,
    error_msg: Option<String>,
}

impl GridViewer {
    pub fn new(
        engine: EngineBridge,
        file_path: String,
        title: SharedString,
        cx: &mut Context<Self>,
    ) -> Self {
        let viewer = Self {
            engine,
            file_path,
            title,
            sheets: Vec::new(),
            active_sheet: 0,
            selected_cell: None,
            col_offset: 0,
            loading: true,
            error_msg: None,
        };
        viewer.reload(cx);
        viewer
    }

    pub fn new_blank(
        engine: EngineBridge,
        title: SharedString,
        _cx: &mut Context<Self>,
    ) -> Self {
        let rows = 30u32;
        let cols = 10u32;
        let headers = (0..cols).map(col_to_letters).collect();
        let cells = (0..rows)
            .map(|_| vec![(String::new(), false, false); cols as usize])
            .collect();
        Self {
            engine,
            file_path: String::new(),
            title,
            sheets: vec![LoadedSheet {
                name: "Sheet1".to_string(),
                rows,
                cols,
                headers,
                cells,
                formulas: Vec::new(),
            }],
            active_sheet: 0,
            selected_cell: Some((0, 0)),
            col_offset: 0,
            loading: false,
            error_msg: None,
        }
    }

    pub fn reload(&self, cx: &mut Context<Self>) {
        if self.file_path.is_empty() {
            return;
        }
        let path = self.file_path.clone();
        let rx = self.engine.spawn_blocking(move || load_grid_file(&path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    match res {
                        Ok(sheets) => {
                            v.sheets = sheets;
                            v.active_sheet = 0;
                            v.selected_cell = None;
                            v.col_offset = 0;
                            v.error_msg = None;
                        }
                        Err(e) => {
                            v.sheets.clear();
                            v.error_msg = Some(e);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn selected_readout(&self) -> Option<(String, String, Option<String>)> {
        let (r, c) = self.selected_cell?;
        let sheet = self.sheets.get(self.active_sheet)?;
        let addr = CellRef::new(r, c);
        let val = sheet
            .cells
            .get(r as usize)
            .and_then(|row| row.get(c as usize))
            .map(|(text, _, _)| text.clone())
            .unwrap_or_default();
        let formula = sheet
            .formulas
            .iter()
            .find(|(a, _)| *a == addr)
            .map(|(_, f)| format!("={}", f));
        Some((addr.a1(), val, formula))
    }
}

pub fn load_grid_file(path: &str) -> Result<Vec<LoadedSheet>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read spreadsheet: {}", e))?;
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    load_grid_bytes(&bytes, &ext)
}

pub fn load_grid_bytes(bytes: &[u8], ext: &str) -> Result<Vec<LoadedSheet>, String> {
    let eng = if ext == "csv" || ext == "tsv" {
        parse_delimited_to_engine(bytes, if ext == "tsv" { '\t' } else { ',' })
    } else {
        import_xlsx_bytes(bytes)?
    };
    Ok(extract_sheets(&eng))
}

fn parse_delimited_to_engine(bytes: &[u8], delim: char) -> GridEngine {
    let text = String::from_utf8_lossy(bytes);
    let parsed_rows = parse_csv_rows(&text, delim);
    let max_cols = parsed_rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1) as u32;
    let max_rows = parsed_rows.len().max(1) as u32;
    let mut eng = GridEngine::new("Sheet1", max_rows, max_cols);
    for (r_idx, row) in parsed_rows.iter().enumerate() {
        for (c_idx, cell) in row.iter().enumerate() {
            if !cell.is_empty() {
                eng.set_cell(
                    CellRef::new(r_idx as u32, c_idx as u32),
                    GridValue::from_input(cell),
                );
            }
        }
    }
    eng
}

fn parse_csv_rows(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut current_row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' && field.is_empty() {
            in_quotes = true;
        } else if ch == delim {
            current_row.push(std::mem::take(&mut field));
        } else if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            current_row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut current_row));
        } else if ch == '\n' {
            current_row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut current_row));
        } else {
            field.push(ch);
        }
    }
    if !field.is_empty() || !current_row.is_empty() {
        current_row.push(field);
        rows.push(current_row);
    }
    rows
}

fn extract_sheets(eng: &GridEngine) -> Vec<LoadedSheet> {
    eng.all_sheets()
        .into_iter()
        .map(|model| {
            let max_used_row = model
                .cells
                .iter()
                .map(|(a, _)| a.row + 1)
                .max()
                .unwrap_or(1)
                .min(model.row_count.max(1));
            let max_used_col = model
                .cells
                .iter()
                .map(|(a, _)| a.col + 1)
                .max()
                .unwrap_or(1)
                .min(model.col_count.max(1))
                .max(8);

            let rows = max_used_row.min(5000);
            let cols = max_used_col.min(64);
            let headers = (0..cols).map(col_to_letters).collect();
            let mut grid_rows = Vec::with_capacity(rows as usize);

            for r in 0..rows {
                let mut row_vec = Vec::with_capacity(cols as usize);
                for c in 0..cols {
                    let addr = CellRef::new(r, c);
                    let display = model.display_cell(addr);
                    let numeric = matches!(model.get_cell(addr), GridValue::Number(_));
                    let bold = model.styles.get(&addr).map(|s| s.bold).unwrap_or(false);
                    row_vec.push((display, numeric, bold));
                }
                grid_rows.push(row_vec);
            }

            let formulas = model
                .formulas
                .iter()
                .map(|(k, v)| (*k, v.clone()))
                .collect();

            LoadedSheet {
                name: model.name.clone(),
                rows,
                cols,
                headers,
                cells: grid_rows,
                formulas,
            }
        })
        .collect()
}

impl Render for GridViewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_sheet = self.sheets.get(self.active_sheet).cloned();
        let readout = self.selected_readout();

        let mut root = div()
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background);

        root = root.child(
            div()
                .h(px(36.0))
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .gap_2()
                .bg(cx.theme().secondary)
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(
                            Icon::new(IconName::ChartPie)
                                .xsmall()
                                .text_color(cx.theme().primary),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(self.title.clone()),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded(px(4.0))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .text_size(px(10.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(if self.file_path.is_empty() {
                                    "Blank Sheet"
                                } else {
                                    "Read-Only"
                                }),
                        )
                        .when_some(active_sheet.as_ref(), |this, sh| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .font_features(tabular_nums())
                                    .child(format!("{} × {}", sh.rows, sh.cols)),
                            )
                        }),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .when_some(readout, |this, (cell, val, formula)| {
                            this.child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(4.0))
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .text_xs()
                                    .text_color(cx.theme().foreground)
                                    .font_features(tabular_nums())
                                    .child(if let Some(f) = formula {
                                        format!("{} = {} ({})", cell, val, f)
                                    } else {
                                        format!("{} = {}", cell, val)
                                    }),
                            )
                        })
                        .when_some(active_sheet.as_ref(), |this, sh| {
                            let max_offset = sh.cols.saturating_sub(6) as usize;
                            this.when(sh.cols > 6, |bar| {
                                bar.child(
                                    Button::new("grid-col-left")
                                        .label("< Col")
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.col_offset = this.col_offset.saturating_sub(4);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("grid-col-right")
                                        .label("Col >")
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.col_offset = (this.col_offset + 4).min(max_offset);
                                            cx.notify();
                                        })),
                                )
                            })
                        })
                        .when(!self.file_path.is_empty(), |bar| {
                            bar.child(
                                Button::new("grid-reload")
                                    .icon(Icon::new(IconName::RefreshCw).xsmall())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reload(cx);
                                    })),
                            )
                        }),
                ),
        );

        if self.loading {
            return root.child(
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Loading spreadsheet..."),
            );
        }

        if let Some(err) = &self.error_msg {
            return root.child(
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .p_6()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(cx.theme().danger)
                            .child("Unable to render spreadsheet"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(err.clone()),
                    ),
            );
        }

        let Some(sheet) = active_sheet else {
            return root.child(
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Workbook has no sheets."),
            );
        };

        let col_start = self.col_offset.min(sheet.cols as usize);
        let col_end = (col_start + 12).min(sheet.cols as usize);
        let visible_headers = sheet.headers[col_start..col_end].to_vec();
        let row_count = sheet.cells.len();
        let selected_cell = self.selected_cell;

        let mut header_row = div()
            .h(px(26.0))
            .w_full()
            .h_flex()
            .bg(cx.theme().secondary)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .w(px(48.0))
                    .h_full()
                    .flex_shrink_0()
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .text_size(px(11.0))
                    .text_color(cx.theme().muted_foreground)
                    .child("#"),
            );
        for hdr in &visible_headers {
            header_row = header_row.child(
                div()
                    .flex_1()
                    .min_w(px(96.0))
                    .h_full()
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .text_size(px(11.0))
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child(hdr.clone()),
            );
        }

        let sheet_cells = sheet.cells.clone();
        root = root
            .child(header_row)
            .child(
                div().flex_1().min_w_0().min_h_0().child(
                    uniform_list(
                        "grid-viewer-rows",
                        row_count,
                        cx.processor(move |_, range: Range<usize>, _, cx| {
                            let mut out = Vec::with_capacity(range.len());
                            for r_idx in range {
                                let row_cells = &sheet_cells[r_idx];
                                let mut row_el = div()
                                    .id(SharedString::from(format!("gv-row-{}", r_idx)))
                                    .h(px(24.0))
                                    .w_full()
                                    .h_flex()
                                    .border_b_1()
                                    .border_color(cx.theme().border)
                                    .child(
                                        div()
                                            .w(px(48.0))
                                            .h_full()
                                            .flex_shrink_0()
                                            .h_flex()
                                            .items_center()
                                            .justify_center()
                                            .bg(cx.theme().secondary)
                                            .border_r_1()
                                            .border_color(cx.theme().border)
                                            .text_size(px(11.0))
                                            .font_features(tabular_nums())
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!("{}", r_idx + 1)),
                                    );
                                for c_idx in col_start..col_end {
                                    let (val, is_num, is_bold) = row_cells
                                        .get(c_idx)
                                        .cloned()
                                        .unwrap_or_default();
                                    let is_sel = selected_cell == Some((r_idx as u32, c_idx as u32));
                                    let is_hdr = r_idx == 0;
                                    row_el = row_el.child(
                                        div()
                                            .id(SharedString::from(format!(
                                                "gv-c-{}-{}",
                                                r_idx, c_idx
                                            )))
                                            .flex_1()
                                            .min_w(px(96.0))
                                            .h_full()
                                            .h_flex()
                                            .items_center()
                                            .when(is_num, |d| d.justify_end())
                                            .px_2()
                                            .border_r_1()
                                            .border_color(if is_sel {
                                                cx.theme().primary
                                            } else {
                                                cx.theme().border
                                            })
                                            .when(is_sel || is_hdr, |d| d.bg(cx.theme().secondary))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.selected_cell =
                                                    Some((r_idx as u32, c_idx as u32));
                                                cx.notify();
                                            }))
                                            .text_xs()
                                            .when(is_bold || is_hdr, |d| d.font_semibold())
                                            .when(is_num, |d| d.font_features(tabular_nums()))
                                            .text_color(cx.theme().foreground)
                                            .truncate()
                                            .child(val),
                                    );
                                }
                                out.push(row_el);
                            }
                            out
                        }),
                    )
                    .size_full(),
                ),
            );

        if !self.sheets.is_empty() {
            let mut sheet_tabs = div()
                .h(px(30.0))
                .h_flex()
                .items_center()
                .gap_1()
                .px_2()
                .bg(cx.theme().secondary)
                .border_t_1()
                .border_color(cx.theme().border);
            for (idx, sh) in self.sheets.iter().enumerate() {
                let active = idx == self.active_sheet;
                sheet_tabs = sheet_tabs.child(
                    Button::new(SharedString::from(format!("gv-sheet-{}", idx)))
                        .label(sh.name.clone())
                        .with_variant(if active {
                            gpui_kit::component::button::ButtonVariant::Secondary
                        } else {
                            gpui_kit::component::button::ButtonVariant::Ghost
                        })
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.active_sheet = idx;
                            this.selected_cell = None;
                            this.col_offset = 0;
                            cx.notify();
                        })),
                );
            }
            root = root.child(sheet_tabs.overflow_x_scrollbar());
        }

        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arunika_grid::export_xlsx_bytes;

    #[test]
    fn grid_viewer_loads_xlsx_and_csv_bytes_readonly() {
        let csv = b"Account,Budget,Variance\n\"Ops, East\",1500000,-25000\n";
        let csv_sheets = load_grid_bytes(csv, "csv").unwrap();
        assert_eq!(csv_sheets.len(), 1);
        assert_eq!(csv_sheets[0].cells[1][0].0, "Ops, East");
        assert!(csv_sheets[0].cells[1][1].1);

        let mut eng = GridEngine::new("PnL", 4, 3);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Metric"));
        eng.set_cell(CellRef::new(1, 0), GridValue::from_input("Revenue"));
        eng.set_cell(CellRef::new(1, 1), GridValue::from_input("100"));
        eng.set_cell(CellRef::new(1, 2), GridValue::from_input("=B2*2"));
        let xlsx = export_xlsx_bytes(&eng.model).unwrap();
        let sheets = load_grid_bytes(&xlsx, "xlsx").unwrap();
        assert_eq!(sheets[0].name, "PnL");
        assert_eq!(sheets[0].cells[1][2].0, "200");
        assert_eq!(sheets[0].formulas.len(), 1);
    }
}
