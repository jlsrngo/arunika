# XLSX Round-Trip Fidelity Report (`arunika-grid`)

Laporan ini mengukur keamanan alur `import_xlsx_bytes` -> `export_workbook_xlsx_bytes` pada `core/arunika-grid` terhadap 18 fixture sintetis yang dibuat dengan `openpyxl 3.1.5` (`core/arunika-grid/tests/fixtures/generate_fixtures.py`) dan diverifikasi ulang oleh `audit_roundtrip.py`.

Tanggal pengukuran: 2026-12-21  
Referensi perilaku: Microsoft Excel (OOXML SpreadsheetML).

## Ringkasan

- **Sebelum perbaikan murah:** 3 Terjaga, 4 Berubah, 11 Hilang.
- **Sesudah perbaikan murah (`b43c240b`):** 9 Terjaga, 3 Berubah, 6 Hilang.
- **Sesudah Batch 1 (`CellStyle` lengkap) & Batch 2 (impor 6 fitur OOXML):** 15 Terjaga, 3 Berubah, 0 Hilang.
- **Sesudah lanjutan (tint tema `theme1.xml`, rich-text `<rPr>`, `SetCondFormat` `expression`):** **16 Terjaga, 2 Berubah, 0 Hilang**.
- **Kebijakan keselamatan aktif:** `import_xlsx_bytes_with_warnings` mengembalikan daftar peringatan untuk 2 detail yang masih berubah (`array_formula`, `theme=` color yang dikonversi menjadi RGB statis), dan tool `grid_ir` **tidak menimpa file `.xlsx` yang sudah ada** secara default (menyimpan salinan `<nama>.arunika.xlsx` kecuali `overwrite: true` dikirim eksplisit).

## Tabel Fidelity per Fitur

| Fitur (Fixture) | Awal | Pasca `b43c240b` | Terkini | Detail Hasil Round-Trip (`openpyxl`) | Peringatan Impor |
| --- | --- | --- | --- | --- | --- |
| `charts` | Hilang | Hilang | **Terjaga** | `orig=2, rt=2` (`Monthly Sales` col, `Monthly Cost` line) | — |
| `comments` | Hilang | Hilang | **Terjaga** | `orig=True, rt=True` (author `Auditor`, teks utuh) | — |
| `conditional_formatting` | Hilang | Hilang | **Terjaga** | `orig_cf=1, rt_cf=1` (`cellIs`, `colorScale`, `expression` + `dxfs` + IR `expression`) | — |
| `custom_numfmt` | Berubah | Terjaga | **Terjaga** | `A1='#,##0.00_);(#,##0.00)'` (built-in ID `39`), `A2='0.0%'` | — |
| `data_validation` | Hilang | Hilang | **Terjaga** | `orig_dv=2, rt_dv=2` (`list` + `whole` between) | — |
| `dates` | Terjaga | Terjaga | **Terjaga** | `2024-01-15` (`yyyy-mm-dd`), `dd/mm/yyyy` | — |
| `defined_names` | Hilang | Hilang | **Terjaga** | `orig=1, rt=1` (`MyRange` = `A1:A2`, `SUM(MyRange)=30`) | — |
| `freeze_pane` | Terjaga | Terjaga | **Terjaga** | `B2 -> B2` | — |
| `hidden_rows_cols` | Hilang | Terjaga | **Terjaga** | `row2=True`, `colB=True` | — |
| `hidden_sheet` | Berubah | Terjaga | **Terjaga** | `state=hidden` terjaga | — |
| `hyperlink` | Hilang | Terjaga | **Terjaga** | `https://example.com/docs` terjaga via external rel | — |
| `merge` | Terjaga | Terjaga | **Terjaga** | `A1:C1 -> A1:C1` | — |
| `print_area_titles` | Hilang | Terjaga | **Terjaga** | `print_area=True`, `print_titles=True`, `orientation=landscape` | — |
| `rich_text` | Hilang | Berubah | **Terjaga** | Teks dan run `<rPr>` terjaga (`Bold and Italic`) | — |
| `sheet_protection` | Hilang | Terjaga | **Terjaga** | Tag `<sheetProtection .../>` dipertahankan | — |
| `table` | Hilang | Hilang | **Terjaga** | `orig=1, rt=1` (`SalesTable`, `A1:C3`, `TableStyleMedium2`) | — |
| `array_formula` | Berubah | Berubah | **Berubah** | Disimpan ulang sebagai formula biasa `'=A1:A2*B1:B2'` (bukan `t="array"`) | Ya |
| `theme_color_fonts` | Berubah | Berubah | **Berubah** | `font=Georgia/14.0`, `bold`, `border`, dan warna visual terjaga via resolusi `theme1.xml` + tint ke RGB statis (`FF4F81BD`, `FFF7F6F0`) | Ya |

> Catatan: Tidak ada lagi fitur berstatus **Hilang** di antara 18 fixture uji. `rich_text` kini menjaga format `<rPr>` penuh, `theme=` + `tint=` diresolusi sesuai spesifikasi ECMA-376 ke RGB statis dari `xl/theme/theme1.xml`, dan `GridIrAction::SetCondFormat` mendukung `kind: "expression"`. Dua fitur berstatus **Berubah** tetap memicu peringatan impor eksplisit.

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
