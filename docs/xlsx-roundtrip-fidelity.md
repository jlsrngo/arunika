# XLSX Round-Trip Fidelity Report (`arunika-grid`)

Laporan ini mengukur keamanan alur `import_xlsx_bytes` -> `export_workbook_xlsx_bytes` pada `core/arunika-grid` terhadap 18 fixture sintetis yang dibuat dengan `openpyxl 3.1.5` (`core/arunika-grid/tests/fixtures/generate_fixtures.py`) dan diverifikasi ulang oleh `audit_roundtrip.py`.

Tanggal pengukuran: 2026-12-21  
Referensi perilaku: Microsoft Excel (OOXML SpreadsheetML).

## Ringkasan

- **Sebelum perbaikan murah:** 3 Terjaga, 4 Berubah, 11 Hilang.
- **Sesudah perbaikan murah (`b43c240b`):** **9 Terjaga, 3 Berubah, 6 Hilang**.
- **Kebijakan keselamatan aktif:** `import_xlsx_bytes_with_warnings` mengembalikan daftar peringatan untuk fitur yang belum dipertahankan, dan tool `grid_ir` **tidak menimpa file `.xlsx` yang sudah ada** secara default (menyimpan salinan `<nama>.arunika.xlsx` kecuali `overwrite: true` dikirim eksplisit).

## Tabel Fidelity per Fitur

| Fitur (Fixture) | Sebelum | Sesudah | Detail Hasil Round-Trip (`openpyxl`) | Peringatan Impor |
| --- | --- | --- | --- | --- |
| `custom_numfmt` | Berubah | **Terjaga** | `A1='#,##0.00_);(#,##0.00)'` (built-in ID `39`), `A2='0.0%'` | — |
| `dates` | Terjaga | **Terjaga** | `2024-01-15` (`yyyy-mm-dd`), `dd/mm/yyyy` | — |
| `freeze_pane` | Terjaga | **Terjaga** | `B2 -> B2` | — |
| `hidden_rows_cols` | Hilang | **Terjaga** | `row2=True`, `colB=True` | — |
| `hidden_sheet` | Berubah | **Terjaga** | `state=hidden` terjaga | — |
| `hyperlink` | Hilang | **Terjaga** | `https://example.com/docs` terjaga via external rel | — |
| `merge` | Terjaga | **Terjaga** | `A1:C1 -> A1:C1` | — |
| `print_area_titles` | Hilang | **Terjaga** | `print_area=True`, `print_titles=True`, `orientation=landscape` | — |
| `sheet_protection` | Hilang | **Terjaga** | Tag `<sheetProtection .../>` dipertahankan | — |
| `array_formula` | Berubah | **Berubah** | Disimpan ulang sebagai formula biasa `'=A1:A2*B1:B2'` (bukan `t="array"`) | Ya |
| `rich_text` | Hilang | **Berubah** | Seluruh teks kini utuh (`Bold and Italic`), namun format `<rPr>` diratakan | Ya |
| `theme_color_fonts` | Berubah | **Berubah** | `bold` dan `border` terjaga; `font=Georgia/14 -> Calibri/11`, `theme` hilang | Ya |
| `charts` | Hilang | **Hilang** | Impor chart OOXML belum diimplementasikan (`2 -> 0`); ekspor dari nol tetap bekerja | Ya |
| `comments` | Hilang | **Hilang** | Impor komentar belum diimplementasikan; ekspor dari nol tetap bekerja | Ya |
| `conditional_formatting` | Hilang | **Hilang** | Impor aturan CF (cell value, color scale, formula) belum diimplementasikan | Ya |
| `data_validation` | Hilang | **Hilang** | Impor aturan DV belum diimplementasikan; ekspor dari nol tetap bekerja | Ya |
| `defined_names` | Hilang | **Hilang** | Impor user defined names belum diimplementasikan (khusus `Print_Area`/`Print_Titles` sudah terjaga) | Ya |
| `table` | Hilang | **Hilang** | Impor `ListObject` belum diimplementasikan; ekspor dari nol tetap bekerja | Ya |

> Catatan: Semua 6 fitur berstatus **Hilang** di atas adalah celah pada jalur **impor** (`import_xlsx_bytes`). Ekspor dari nol lewat `GridIrAction` / `GridEngine` untuk `charts`, `comments`, `conditional_formatting`, `data_validation`, `defined_names`, dan `table` tetap tersedia dan diuji oleh `oracle_gridcraft.rs`.

## Verifikasi Satuan Lebar Kolom

Uji ekspor piksel `100`, `210`, dan `300` px lalu dibaca ulang `openpyxl`:

| Lebar Piksel | Rumus Lama (`px / 7.5`) | Rumus Excel Calibri 11 MDW=7 (`(px - 5) / 7`) | Hasil Baru (`b43c240b`) |
| --- | --- | --- | --- |
| `100 px` | `13.33` | `13.57` | **`13.57`** |
| `210 px` | `28.00` | `29.29` | **`29.29`** |
| `300 px` | `40.00` | `42.14` | **`42.14`** |

Rumus lama `px / 7.5` mempersempit kolom sebesar `1.8%` sampai `5.1%` (`2.14` karakter pada `300 px`), sehingga berisiko memicu `####` atau pemotongan angka mata uang. Rumus baru memakai formula OOXML Calibri 11 standar (`MDW = 7 px`, padding `5 px`):

- Ekspor: `(((px - 5.0) / 7.0).max(1.0) * 100.0 + 0.5).floor() / 100.0`
- Impor: `px = width_chars * 7.0 + 5.0`

## Verifikasi Visual PDF (`soffice`)

- **Belum dijalankan**: LibreOffice (`soffice`) tidak terpasang pada mesin pengujian Windows ini.
