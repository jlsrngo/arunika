use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use arunika_grid::{
    BorderStyle, CellRef, GridEngine, GridModel, GridValue, TextAlign, col_to_letters,
    export_workbook_xlsx_bytes, import_xlsx_bytes_with_warnings,
};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::{
    ScrollableElement as _, Scrollbar, ScrollbarHandle as _, ScrollbarMode,
};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    UniformListScrollHandle, Window, div, point, prelude::FluentBuilder as _, px, uniform_list,
};
use std::ops::Range;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct LoadedCell {
    pub text: String,
    pub is_num: bool,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub fill_rgb: Option<u32>,
    pub font_rgb: Option<u32>,
    pub align: Option<TextAlign>,
    pub double_bottom: bool,
    pub font_size: Option<u16>,
    pub indent: u8,
    pub wrap_text: bool,
}

#[derive(Debug, Clone)]
pub struct LoadedSheet {
    pub name: String,
    pub rows: u32,
    pub cols: u32,
    pub headers: Vec<String>,
    pub cells: Vec<Vec<LoadedCell>>,
    pub formulas: Vec<(CellRef, String)>,
}

#[derive(Debug, Clone)]
pub struct LoadedWorkbook {
    pub sheets: Vec<LoadedSheet>,
    pub warnings: Vec<String>,
    pub engine: GridEngine,
}

fn parse_hex_u32(hex: &str) -> Option<u32> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        u32::from_str_radix(clean, 16).ok()
    } else {
        None
    }
}

fn srgb_channel_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * srgb_channel_to_linear(r)
        + 0.7152 * srgb_channel_to_linear(g)
        + 0.0722 * srgb_channel_to_linear(b)
}

fn rgb_u32_luminance(rgb: u32) -> f32 {
    let r = ((rgb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xFF) as f32 / 255.0;
    let b = (rgb & 0xFF) as f32 / 255.0;
    relative_luminance(r, g, b)
}

fn contrast_ratio(l1: f32, l2: f32) -> f32 {
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn resolve_cell_fg_color(
    font_rgb: Option<u32>,
    explicit_fill_rgb: Option<u32>,
    bg_hsla: gpui_kit::Hsla,
    theme_fg: gpui_kit::Hsla,
) -> gpui_kit::Hsla {
    let bg_rgba: gpui_kit::Rgba = bg_hsla.into();
    let bg_lum = explicit_fill_rgb
        .map(rgb_u32_luminance)
        .unwrap_or_else(|| relative_luminance(bg_rgba.r, bg_rgba.g, bg_rgba.b));
    let ink_for_fill = if bg_lum < 0.4 {
        gpui_kit::rgb(0xFFFFFF).into()
    } else {
        gpui_kit::rgb(0x111827).into()
    };
    if let Some(rgb) = font_rgb {
        let fg_lum = rgb_u32_luminance(rgb);
        if contrast_ratio(fg_lum, bg_lum) >= 3.0 {
            gpui_kit::rgb(rgb).into()
        } else if explicit_fill_rgb.is_some() {
            ink_for_fill
        } else {
            theme_fg
        }
    } else if explicit_fill_rgb.is_some() {
        let tf_rgba: gpui_kit::Rgba = theme_fg.into();
        let tf_lum = relative_luminance(tf_rgba.r, tf_rgba.g, tf_rgba.b);
        if contrast_ratio(tf_lum, bg_lum) >= 3.0 {
            theme_fg
        } else {
            ink_for_fill
        }
    } else {
        theme_fg
    }
}

const ROW_HDR_WIDTH: f32 = 48.0;
const COL_WIDTH: f32 = 108.0;
const HEADER_HEIGHT: f32 = 26.0;

pub struct GridViewer {
    engine: EngineBridge,
    file_path: String,
    title: SharedString,
    workbook: Option<GridEngine>,
    sheets: Vec<LoadedSheet>,
    warnings: Vec<String>,
    active_sheet: usize,
    selected_cell: Option<(u32, u32)>,
    editing: bool,
    dirty: bool,
    saving: bool,
    save_status: Option<(bool, String)>,
    edit_cell: Option<(u32, u32)>,
    edit_input: Option<Entity<InputState>>,
    _edit_sub: Option<Subscription>,
    h_scroll: ScrollHandle,
    v_scroll: UniformListScrollHandle,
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
            workbook: None,
            sheets: Vec::new(),
            warnings: Vec::new(),
            active_sheet: 0,
            selected_cell: None,
            editing: false,
            dirty: false,
            saving: false,
            save_status: None,
            edit_cell: None,
            edit_input: None,
            _edit_sub: None,
            h_scroll: ScrollHandle::new(),
            v_scroll: UniformListScrollHandle::new(),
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
        let eng = GridEngine::new("Sheet1", rows, cols);
        let headers = (0..cols).map(col_to_letters).collect();
        let cells = (0..rows)
            .map(|_| vec![LoadedCell::default(); cols as usize])
            .collect();
        Self {
            engine,
            file_path: String::new(),
            title,
            workbook: Some(eng),
            sheets: vec![LoadedSheet {
                name: "Sheet1".to_string(),
                rows,
                cols,
                headers,
                cells,
                formulas: Vec::new(),
            }],
            warnings: Vec::new(),
            active_sheet: 0,
            selected_cell: Some((0, 0)),
            editing: true,
            dirty: false,
            saving: false,
            save_status: None,
            edit_cell: None,
            edit_input: None,
            _edit_sub: None,
            h_scroll: ScrollHandle::new(),
            v_scroll: UniformListScrollHandle::new(),
            loading: false,
            error_msg: None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn status_items(&self) -> Vec<SharedString> {
        let mut items = Vec::new();
        let total = self.sheets.len();
        if total > 0 {
            let idx = self.active_sheet.min(total - 1);
            let sh = &self.sheets[idx];
            items.push(format!("Sheet {}/{} ({})", idx + 1, total, sh.name).into());
            items.push(format!("{} × {}", sh.rows, sh.cols).into());
        }
        items.push(if self.dirty { "Modified" } else { "Saved" }.into());
        items.push("Spreadsheet".into());
        items
    }

    pub fn reload(&self, cx: &mut Context<Self>) {
        if self.file_path.is_empty() {
            return;
        }
        let path = self.file_path.clone();
        let rx = self
            .engine
            .spawn_blocking(move || load_grid_file_with_warnings(&path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.dirty = false;
                    v.save_status = None;
                    v.edit_cell = None;
                    match res {
                        Ok(wb) => {
                            let keep_sheet = v.active_sheet.min(wb.sheets.len().saturating_sub(1));
                            v.sheets = wb.sheets;
                            v.warnings = wb.warnings;
                            v.workbook = Some(wb.engine);
                            v.active_sheet = keep_sheet;
                            v.error_msg = None;
                        }
                        Err(e) => {
                            v.workbook = None;
                            v.sheets.clear();
                            v.warnings.clear();
                            v.error_msg = Some(e);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn ensure_edit_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(existing) = &self.edit_input {
            return existing.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx));
        let sub = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            match event {
                InputEvent::Change => {
                    if let (Some((r, c)), Some(inp)) = (this.edit_cell, this.edit_input.as_ref()) {
                        let current = this.raw_cell_input(r, c);
                        let val = inp.read(cx).value().to_string();
                        if val != current {
                            this.dirty = true;
                            this.save_status = None;
                            cx.notify();
                        }
                    }
                }
                InputEvent::PressEnter { .. } => {
                    if let Some((r, c)) = this.edit_cell {
                        this.commit_active_edit(cx);
                        let max_r = this
                            .sheets
                            .get(this.active_sheet)
                            .map(|s| s.rows.saturating_sub(1))
                            .unwrap_or(r);
                        let next_r = (r + 1).min(max_r);
                        this.begin_cell_edit(next_r, c, window, cx);
                    }
                }
                _ => {}
            }
        });
        self.edit_input = Some(input.clone());
        self._edit_sub = Some(sub);
        input
    }

    fn raw_cell_input(&self, r: u32, c: u32) -> String {
        let Some(sheet) = self.sheets.get(self.active_sheet) else {
            return String::new();
        };
        let addr = CellRef::new(r, c);
        if let Some((_, f)) = sheet.formulas.iter().find(|(a, _)| *a == addr) {
            return format!("={}", f);
        }
        sheet
            .cells
            .get(r as usize)
            .and_then(|row| row.get(c as usize))
            .map(|cell| cell.text.clone())
            .unwrap_or_default()
    }

    fn commit_active_edit(&mut self, cx: &mut Context<Self>) {
        let Some((r, c)) = self.edit_cell else {
            return;
        };
        let Some(inp) = self.edit_input.as_ref() else {
            return;
        };
        let new_val = inp.read(cx).value().to_string();
        let prev_val = self.raw_cell_input(r, c);
        if new_val == prev_val {
            return;
        }
        if let Some(eng) = self.workbook.as_mut() {
            let min_cols = self
                .sheets
                .get(self.active_sheet)
                .map(|s| s.cols)
                .unwrap_or(8);
            let min_rows = self
                .sheets
                .get(self.active_sheet)
                .map(|s| s.rows)
                .unwrap_or(1);
            if let Some(updated) =
                apply_grid_cell_edit(eng, self.active_sheet, r, c, &new_val, min_rows, min_cols)
            {
                if let Some(slot) = self.sheets.get_mut(self.active_sheet) {
                    *slot = updated;
                }
                self.dirty = true;
                self.save_status = None;
            }
        }
    }

    fn begin_cell_edit(&mut self, r: u32, c: u32, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit_cell.is_some() && self.edit_cell != Some((r, c)) {
            self.commit_active_edit(cx);
        }
        self.selected_cell = Some((r, c));
        self.edit_cell = Some((r, c));
        let val = self.raw_cell_input(r, c);
        let inp = self.ensure_edit_input(window, cx);
        inp.update(cx, |st, cx| {
            st.set_value(val, window, cx);
            st.focus(window, cx);
        });
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.file_path.is_empty() || self.saving {
            return;
        }
        self.commit_active_edit(cx);
        let Some(eng) = self.workbook.clone() else {
            return;
        };
        let path = self.file_path.clone();
        let active_sheet = self.active_sheet;
        self.saving = true;
        self.save_status = None;
        cx.notify();
        let rx = self
            .engine
            .spawn_blocking(move || save_grid_to_path(&eng, active_sheet, &path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.saving = false;
                    match res {
                        Ok(()) => {
                            v.dirty = false;
                            v.save_status = Some((
                                true,
                                rust_i18n::t!("viewers.common.saved").to_string(),
                            ));
                        }
                        Err(err) => {
                            v.save_status = Some((
                                false,
                                rust_i18n::t!("viewers.common.save_error", err = err).to_string(),
                            ));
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
            .map(|cell| cell.text.clone())
            .unwrap_or_default();
        let formula = sheet
            .formulas
            .iter()
            .find(|(a, _)| *a == addr)
            .map(|(_, f)| format!("={}", f));
        Some((addr.a1(), val, formula))
    }
}

pub fn load_grid_file_with_warnings(path: &str) -> Result<LoadedWorkbook, String> {
    let bytes = std::fs::read(path).map_err(|e| rust_i18n::t!("viewers.grid.read_error", err = e).to_string())?;
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    load_grid_bytes_with_warnings(&bytes, &ext)
}

pub fn load_grid_bytes_with_warnings(
    bytes: &[u8],
    ext: &str,
) -> Result<LoadedWorkbook, String> {
    let (eng, warnings) = if ext == "csv" || ext == "tsv" {
        (
            parse_delimited_to_engine(bytes, if ext == "tsv" { '\t' } else { ',' }),
            Vec::new(),
        )
    } else {
        import_xlsx_bytes_with_warnings(bytes)?
    };
    Ok(LoadedWorkbook {
        sheets: extract_sheets(&eng),
        warnings,
        engine: eng,
    })
}

fn switch_engine_sheet_index(eng: &mut GridEngine, index: usize) -> bool {
    if eng.active_sheet == index {
        return true;
    }
    let Some(name) = eng.all_sheets().get(index).map(|s| s.name.clone()) else {
        return false;
    };
    eng.switch_sheet(&name).is_ok()
}

pub fn apply_grid_cell_edit(
    eng: &mut GridEngine,
    sheet_idx: usize,
    row: u32,
    col: u32,
    raw: &str,
    min_rows: u32,
    min_cols: u32,
) -> Option<LoadedSheet> {
    if !switch_engine_sheet_index(eng, sheet_idx) {
        return None;
    }
    let needed_rows = (row + 1).max(min_rows);
    let needed_cols = (col + 1).max(min_cols);
    if eng.model.row_count < needed_rows {
        eng.model.row_count = needed_rows;
    }
    if eng.model.col_count < needed_cols {
        eng.model.col_count = needed_cols;
    }
    eng.set_cell(CellRef::new(row, col), GridValue::from_input(raw));
    eng.recalc_workbook();
    Some(extract_single_sheet(&eng.model, min_rows, min_cols))
}

pub fn save_grid_to_path(eng: &GridEngine, active_sheet: usize, path: &str) -> Result<(), String> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let bytes = if ext == "csv" || ext == "tsv" {
        let sheets = eng.all_sheets();
        let sheet = sheets
            .get(active_sheet)
            .or_else(|| sheets.first())
            .ok_or_else(|| "No sheet available".to_string())?;
        let text = if ext == "tsv" {
            let max_r = sheet.cells.iter().map(|(c, _)| c.row).max().unwrap_or(0);
            let max_c = sheet.cells.iter().map(|(c, _)| c.col).max().unwrap_or(0);
            (0..=max_r)
                .map(|r| {
                    (0..=max_c)
                        .map(|c| sheet.get_cell(CellRef::new(r, c)).as_display_string())
                        .collect::<Vec<_>>()
                        .join("\t")
                })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            sheet.to_csv()
        };
        text.into_bytes()
    } else {
        export_workbook_xlsx_bytes(&eng.all_sheets())?
    };
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

pub fn load_grid_file(path: &str) -> Result<Vec<LoadedSheet>, String> {
    load_grid_file_with_warnings(path).map(|wb| wb.sheets)
}

pub fn load_grid_bytes(bytes: &[u8], ext: &str) -> Result<Vec<LoadedSheet>, String> {
    load_grid_bytes_with_warnings(bytes, ext).map(|wb| wb.sheets)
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

fn extract_single_sheet(model: &GridModel, min_rows: u32, min_cols: u32) -> LoadedSheet {
    let max_used_row = model
        .cells
        .iter()
        .map(|(a, _)| a.row + 1)
        .max()
        .unwrap_or(1)
        .min(model.row_count.max(1))
        .max(min_rows);
    let max_used_col = model
        .cells
        .iter()
        .map(|(a, _)| a.col + 1)
        .max()
        .unwrap_or(1)
        .min(model.col_count.max(1))
        .max(8)
        .max(min_cols);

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
            let style = model.styles.get(&addr);
            row_vec.push(LoadedCell {
                text: display,
                is_num: numeric,
                bold: style.is_some_and(|s| s.bold),
                italic: style.is_some_and(|s| s.italic),
                underline: style.is_some_and(|s| s.underline),
                fill_rgb: style.and_then(|s| s.fill_hex.as_deref()).and_then(parse_hex_u32),
                font_rgb: style
                    .and_then(|s| s.font_color_hex.as_deref())
                    .and_then(parse_hex_u32),
                align: style.and_then(|s| s.align),
                double_bottom: style.is_some_and(|s| s.border == Some(BorderStyle::Double)),
                font_size: style.and_then(|s| s.font_size),
                indent: style.map(|s| s.indent).unwrap_or(0),
                wrap_text: style.is_some_and(|s| s.wrap_text),
            });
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
}

fn extract_sheets(eng: &GridEngine) -> Vec<LoadedSheet> {
    eng.all_sheets()
        .into_iter()
        .map(|model| extract_single_sheet(model, 1, 8))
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
                                .text_color(if self.dirty {
                                    cx.theme().primary
                                } else {
                                    cx.theme().muted_foreground
                                })
                                .child(if self.dirty {
                                    rust_i18n::t!("viewers.common.unsaved").to_string()
                                } else if self.editing {
                                    rust_i18n::t!("viewers.common.editing").to_string()
                                } else if self.file_path.is_empty() {
                                    rust_i18n::t!("viewers.grid.blank_sheet").to_string()
                                } else {
                                    rust_i18n::t!("viewers.common.read_only").to_string()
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
                            this.when(sh.cols > 6, |bar| {
                                bar.child(
                                    Button::new("grid-col-left")
                                        .label(rust_i18n::t!("viewers.grid.col_left").to_string())
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let cur_x = f32::from(this.h_scroll.offset().x);
                                            let max_x = f32::from(this.h_scroll.max_offset().x);
                                            let next_x = (cur_x + COL_WIDTH * 4.0).clamp(-max_x, 0.0);
                                            this.h_scroll.set_offset(point(px(next_x), px(0.0)));
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("grid-col-right")
                                        .label(rust_i18n::t!("viewers.grid.col_right").to_string())
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let cur_x = f32::from(this.h_scroll.offset().x);
                                            let max_x = f32::from(this.h_scroll.max_offset().x);
                                            let next_x = (cur_x - COL_WIDTH * 4.0).clamp(-max_x, 0.0);
                                            this.h_scroll.set_offset(point(px(next_x), px(0.0)));
                                            cx.notify();
                                        })),
                                )
                            })
                        })
                        .when_some(self.save_status.as_ref(), |bar, (ok, msg)| {
                            bar.child(
                                div()
                                    .text_xs()
                                    .text_color(if *ok {
                                        cx.theme().primary
                                    } else {
                                        cx.theme().danger
                                    })
                                    .child(msg.clone()),
                            )
                        })
                        .when(self.editing && !self.file_path.is_empty(), |bar| {
                            let btn = Button::new("grid-save")
                                .icon(Icon::new(AssetIcon::Save).xsmall())
                                .label(rust_i18n::t!("viewers.common.save").to_string())
                                .xsmall()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save(cx);
                                }));
                            bar.child(if self.dirty { btn.primary() } else { btn.secondary() })
                        })
                        .child(
                            Button::new("grid-toggle-edit")
                                .icon(if self.editing {
                                    Icon::new(IconName::Eye).xsmall()
                                } else {
                                    Icon::new(AssetIcon::Pencil).xsmall()
                                })
                                .label(if self.editing {
                                    rust_i18n::t!("viewers.common.view").to_string()
                                } else {
                                    rust_i18n::t!("viewers.common.edit").to_string()
                                })
                                .secondary()
                                .xsmall()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this.editing {
                                        this.commit_active_edit(cx);
                                        this.edit_cell = None;
                                        this.editing = false;
                                    } else {
                                        this.editing = true;
                                        if let Some((r, c)) = this.selected_cell {
                                            this.begin_cell_edit(r, c, window, cx);
                                            return;
                                        }
                                    }
                                    cx.notify();
                                })),
                        )
                        .when(!self.file_path.is_empty() && !self.editing, |bar| {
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
                    .child(rust_i18n::t!("viewers.grid.loading").to_string()),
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
                            .child(rust_i18n::t!("viewers.grid.render_error").to_string()),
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
                    .child(rust_i18n::t!("viewers.grid.no_sheets").to_string()),
            );
        };

        let col_count = sheet.headers.len();
        let table_w = ROW_HDR_WIDTH + (col_count as f32) * COL_WIDTH;
        let row_count = sheet.cells.len();
        let selected_cell = self.selected_cell;

        let mut header_row = div()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .flex_shrink_0()
            .h_flex()
            .bg(cx.theme().secondary)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .w(px(ROW_HDR_WIDTH))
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
        for hdr in &sheet.headers {
            header_row = header_row.child(
                div()
                    .w(px(COL_WIDTH))
                    .flex_shrink_0()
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

        if !self.warnings.is_empty() {
            root = root.child(
                div()
                    .w_full()
                    .px_3()
                    .py_1()
                    .bg(cx.theme().secondary)
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.warnings.join(" | ")),
            );
        }

        let sheet_cells = sheet.cells.clone();
        let is_editing = self.editing;
        let edit_cell = self.edit_cell;
        let edit_input = self.edit_input.clone();
        let v_scroll_for_list = self.v_scroll.clone();
        let v_scroll_for_bar = self.v_scroll.clone();
        let h_scroll_for_div = self.h_scroll.clone();
        let h_scroll_for_bar = self.h_scroll.clone();
        root = root.child(
            div()
                .id("grid-scroll-viewport")
                .relative()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .child(
                    div()
                        .id("grid-h-scroll")
                        .size_full()
                        .overflow_x_scroll()
                        .track_scroll(&h_scroll_for_div)
                        .child(
                            div()
                                .v_flex()
                                .h_full()
                                .w(px(table_w))
                                .min_w_full()
                                .child(header_row)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_h_0()
                                        .w_full()
                                        .child(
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
                                                                    .w(px(ROW_HDR_WIDTH))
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
                                                        for c_idx in 0..col_count {
                                                            let cell = row_cells
                                                                .get(c_idx)
                                                                .cloned()
                                                                .unwrap_or_default();
                                                            let is_sel = selected_cell == Some((r_idx as u32, c_idx as u32));
                                                            let is_hdr = r_idx == 0;
                                                            let justify = match cell.align {
                                                                Some(TextAlign::Left) => Some(false),
                                                                Some(TextAlign::Center) => None,
                                                                Some(TextAlign::Right) => Some(true),
                                                                None => {
                                                                    if cell.is_num {
                                                                        Some(true)
                                                                    } else {
                                                                        Some(false)
                                                                    }
                                                                }
                                                            };
                                                            let explicit_fill = if is_sel {
                                                                None
                                                            } else {
                                                                cell.fill_rgb
                                                            };
                                                            let bg_color = if is_sel {
                                                                Some(cx.theme().secondary)
                                                            } else if let Some(rgb) = cell.fill_rgb {
                                                                Some(gpui_kit::rgb(rgb).into())
                                                            } else if is_hdr {
                                                                Some(cx.theme().secondary)
                                                            } else {
                                                                None
                                                            };
                                                            let effective_bg = bg_color
                                                                .unwrap_or(cx.theme().background);
                                                            let fg_color = resolve_cell_fg_color(
                                                                cell.font_rgb,
                                                                explicit_fill,
                                                                effective_bg,
                                                                cx.theme().foreground,
                                                            );
                                                            let is_cell_input = is_editing
                                                                && edit_cell
                                                                    == Some((
                                                                        r_idx as u32,
                                                                        c_idx as u32,
                                                                    ));
                                                            let cell_el = div()
                                                                .id(SharedString::from(format!(
                                                                    "gv-c-{}-{}",
                                                                    r_idx, c_idx
                                                                )))
                                                                .w(px(COL_WIDTH))
                                                                .flex_shrink_0()
                                                                .h_full()
                                                                .h_flex()
                                                                .items_center()
                                                                .when(
                                                                    !is_cell_input
                                                                        && justify == Some(true),
                                                                    |d| d.justify_end(),
                                                                )
                                                                .when(
                                                                    !is_cell_input
                                                                        && justify.is_none(),
                                                                    |d| d.justify_center(),
                                                                )
                                                                .when(!is_cell_input, |d| d.px_2())
                                                                .when(
                                                                    !is_cell_input
                                                                        && cell.indent > 0,
                                                                    |d| {
                                                                        d.pl(px(8.0
                                                                            + cell.indent as f32
                                                                                * 10.0))
                                                                    },
                                                                )
                                                                .border_r_1()
                                                                .border_color(if is_sel {
                                                                    cx.theme().primary
                                                                } else {
                                                                    cx.theme().border
                                                                })
                                                                .when(is_cell_input, |d| {
                                                                    d.border_1()
                                                                        .border_color(
                                                                            cx.theme().primary,
                                                                        )
                                                                        .bg(cx.theme().background)
                                                                })
                                                                .when(cell.double_bottom, |d| {
                                                                    d.border_b_2().border_color(cx.theme().foreground)
                                                                })
                                                                .when(!is_cell_input, |d| {
                                                                    d.when_some(bg_color, |d, c| d.bg(c))
                                                                })
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _, window, cx| {
                                                                        if this.editing {
                                                                            if this.edit_cell
                                                                                != Some((
                                                                                    r_idx as u32,
                                                                                    c_idx as u32,
                                                                                ))
                                                                            {
                                                                                this.begin_cell_edit(
                                                                                    r_idx as u32,
                                                                                    c_idx as u32,
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                            }
                                                                        } else {
                                                                            this.selected_cell =
                                                                                Some((
                                                                                    r_idx as u32,
                                                                                    c_idx as u32,
                                                                                ));
                                                                            cx.notify();
                                                                        }
                                                                    },
                                                                ))
                                                                .text_xs()
                                                                .when_some(cell.font_size, |d, sz| {
                                                                    d.text_size(px(sz.clamp(9, 18) as f32))
                                                                })
                                                                .when(cell.bold || is_hdr, |d| d.font_semibold())
                                                                .when(cell.italic, |d| d.italic())
                                                                .when(cell.underline, |d| d.underline())
                                                                .when(cell.is_num, |d| d.font_features(tabular_nums()))
                                                                .text_color(fg_color)
                                                                .when(!is_cell_input && !cell.wrap_text, |d| d.truncate());
                                                            let cell_el = if is_cell_input {
                                                                if let Some(inp) =
                                                                    edit_input.as_ref()
                                                                {
                                                                    cell_el.child(
                                                                        Input::new(inp)
                                                                            .appearance(false)
                                                                            .bordered(false)
                                                                            .xsmall()
                                                                            .w_full(),
                                                                    )
                                                                } else {
                                                                    cell_el.child(cell.text)
                                                                }
                                                            } else {
                                                                cell_el.child(cell.text)
                                                            };
                                                            row_el = row_el.child(cell_el);
                                                        }
                                                        out.push(row_el);
                                                    }
                                                    out
                                                }),
                                            )
                                            .track_scroll(&v_scroll_for_list)
                                            .size_full(),
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(HEADER_HEIGHT))
                        .right_0()
                        .bottom_0()
                        .left_0()
                        .child(
                            Scrollbar::vertical(&v_scroll_for_bar)
                                .id("grid-v-scrollbar")
                                .mode(ScrollbarMode::Always)
                                .viewport_from_layout(),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(
                            Scrollbar::horizontal(&h_scroll_for_bar)
                                .id("grid-h-scrollbar")
                                .mode(ScrollbarMode::Always)
                                .viewport_from_layout(),
                        ),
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
                            this.commit_active_edit(cx);
                            this.edit_cell = None;
                            this.active_sheet = idx;
                            this.selected_cell = None;
                            this.h_scroll.set_offset(point(px(0.0), px(0.0)));
                            this.v_scroll.set_offset(point(px(0.0), px(0.0)));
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
        assert_eq!(csv_sheets[0].cells[1][0].text, "Ops, East");
        assert!(csv_sheets[0].cells[1][1].is_num);

        let mut eng = GridEngine::new("PnL", 4, 3);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Metric"));
        eng.set_cell(CellRef::new(1, 0), GridValue::from_input("Revenue"));
        eng.set_cell(CellRef::new(1, 1), GridValue::from_input("100"));
        eng.set_cell(CellRef::new(1, 2), GridValue::from_input("=B2*2"));
        eng.model.set_style(
            arunika_grid::RangeRef::parse("C2:C2").unwrap(),
            arunika_grid::CellStyle {
                bold: true,
                italic: true,
                underline: true,
                fill_hex: Some("1F4E79".to_string()),
                font_color_hex: Some("FFFFFF".to_string()),
                align: Some(TextAlign::Center),
                border: Some(BorderStyle::Double),
                font_size: Some(13),
                indent: 2,
                wrap_text: true,
                ..Default::default()
            },
        );
        let xlsx = export_xlsx_bytes(&eng.model).unwrap();
        let wb = load_grid_bytes_with_warnings(&xlsx, "xlsx").unwrap();
        assert!(wb.warnings.is_empty());
        assert_eq!(wb.sheets[0].name, "PnL");
        let c2 = &wb.sheets[0].cells[1][2];
        assert_eq!(c2.text, "200");
        assert!(c2.bold && c2.italic && c2.underline && c2.double_bottom && c2.wrap_text);
        assert_eq!(c2.fill_rgb, Some(0x1F4E79));
        assert_eq!(c2.font_rgb, Some(0xFFFFFF));
        assert_eq!(c2.align, Some(TextAlign::Center));
        assert_eq!(c2.font_size, Some(13));
        assert_eq!(c2.indent, 2);
        assert_eq!(wb.sheets[0].formulas.len(), 1);
    }

    #[test]
    fn grid_viewer_edits_and_saves_xlsx_roundtrip() {
        let mut eng = GridEngine::new("Data", 4, 3);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Item"));
        eng.set_cell(CellRef::new(1, 0), GridValue::from_input("Pen"));
        eng.set_cell(CellRef::new(1, 1), GridValue::from_input("10"));
        eng.set_cell(CellRef::new(1, 2), GridValue::from_input("=B2*3"));

        let updated = apply_grid_cell_edit(&mut eng, 0, 1, 1, "25", 4, 8).unwrap();
        assert_eq!(updated.cells[1][1].text, "25");
        assert_eq!(updated.cells[1][2].text, "75");

        let tmp = std::env::temp_dir().join(format!("arunika_grid_edit_{}.xlsx", std::process::id()));
        let tmp_str = tmp.to_string_lossy().to_string();
        save_grid_to_path(&eng, 0, &tmp_str).unwrap();
        let reloaded = load_grid_file_with_warnings(&tmp_str).unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(reloaded.sheets[0].cells[1][1].text, "25");
        assert_eq!(reloaded.sheets[0].cells[1][2].text, "75");
    }

    #[test]
    fn resolves_readable_fg_color_across_dark_and_light_backgrounds() {
        let dark_bg: gpui_kit::Hsla = gpui_kit::rgb(0x111114).into();
        let light_fg: gpui_kit::Hsla = gpui_kit::rgb(0xF4F4F5).into();
        let light_bg: gpui_kit::Hsla = gpui_kit::rgb(0xFFFFFF).into();
        let dark_fg: gpui_kit::Hsla = gpui_kit::rgb(0x111827).into();

        assert_eq!(
            resolve_cell_fg_color(Some(0x000000), None, dark_bg, light_fg),
            light_fg
        );
        assert_eq!(
            resolve_cell_fg_color(Some(0x000000), Some(0xF8CBAD), gpui_kit::rgb(0xF8CBAD).into(), light_fg),
            gpui_kit::rgb(0x000000).into()
        );
        assert_eq!(
            resolve_cell_fg_color(None, Some(0xF8CBAD), gpui_kit::rgb(0xF8CBAD).into(), light_fg),
            gpui_kit::rgb(0x111827).into()
        );
        assert_eq!(
            resolve_cell_fg_color(Some(0xFFFFFF), None, light_bg, dark_fg),
            dark_fg
        );
        assert_eq!(
            resolve_cell_fg_color(Some(0xEF4444), None, dark_bg, light_fg),
            gpui_kit::rgb(0xEF4444).into()
        );
    }
}
