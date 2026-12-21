# XLSX Round-Trip Fidelity Report (`arunika-grid`)

Laporan ini mengukur keamanan alur `import_xlsx_bytes` -> `export_workbook_xlsx_bytes` pada `core/arunika-grid` terhadap 18 fixture sintetis yang dibuat dengan `openpyxl 3.1.5` (`core/arunika-grid/tests/fixtures/generate_fixtures.py`) dan diverifikasi ulang oleh `audit_roundtrip.py`.

Tanggal pengukuran: 2026-12-21  
Referensi perilaku: Microsoft Excel (OOXML SpreadsheetML).

## Ringkasan

- **Sebelum perbaikan murah:** 3 Terjaga, 4 Berubah, 11 Hilang.
- **Sesudah perbaikan murah (`b43c240b`):** 9 Terjaga, 3 Berubah, 6 Hilang.
- **Sesudah Batch 1 (`CellStyle` lengkap) & Batch 2 (impor 6 fitur OOXML):** 15 Terjaga, 3 Berubah, 0 Hilang.
- **Sesudah lanjutan (tint tema `theme1.xml`, rich-text `<rPr>`, `SetCondFormat` `expression`):** 16 Terjaga, 2 Berubah, 0 Hilang.
- **Sesudah final (`array_formula` `t="array"`/`ref` + slot dinamis `theme=`/`tint=` + `xl/theme/theme1.xml`):** **18 Terjaga, 0 Berubah, 0 Hilang**.
- **Tambahan di luar 18 fixture:** dukungan warna `indexed=` (palet ECMA-376 64 warna + override `<indexedColors>`), evaluasi formula what-if `<f t="dataTable" .../>` (1D kolom, 1D baris, dan 2D terverifikasi silang dengan LibreOffice Calc `26.8.3.1`), *pass-through* gambar/logo tersemat `xl/media/*`, *pass-through* macro `.xlsm` (`xl/vbaProject.bin`, `codeName`, `macroEnabled.main+xml`, penjagaan ekstensi `.xlsm` di `grid_ir`), dan *pass-through* `xl/pivotTables/` + `xl/pivotCache/` dengan injeksi `refreshOnLoad="1"`.
- **Kebijakan keselamatan aktif:** `import_xlsx_bytes_with_warnings` tetap memberi peringatan eksplisit saat mengimpor `xl/pivotTables/` (dijaga sebagai *pass-through XML* dengan `refreshOnLoad="1"`, tidak dihitung ulang oleh Arunika), dan tool `grid_ir` **tidak menimpa file `.xlsx`/`.xlsm` yang sudah ada** secara default (menyimpan salinan `<nama>.arunika.<ext>` kecuali `overwrite: true` dikirim eksplisit).

## Tabel Fidelity per Fitur

| Fitur (Fixture) | Awal | Pasca `b43c240b` | Terkini | Detail Hasil Round-Trip (`openpyxl`) | Peringatan Impor |
| --- | --- | --- | --- | --- | --- |
| `array_formula` | Berubah | Berubah | **Terjaga** | `t="array"` dan `ref="C1:C2"` terjaga penuh | — |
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
| `theme_color_fonts` | Berubah | Berubah | **Terjaga** | `font=Georgia/14.0`, `theme=4`, `fill_theme=2/tint=0.5`, `xl/theme/theme1.xml` terjaga dinamis; RGB teresolusi tetap tersedia di `CellStyle` (`FF4F81BD`, `FFF7F6F0`) | — |

> Catatan: Seluruh **18/18** fixture uji kini berstatus **Terjaga** tanpa peringatan false-positive. Peringatan impor tetap aktif untuk fitur yang memang belum dipertahankan (`xl/vbaProject.bin`, `xl/pivotTables/`, `xl/media/`, `t="dataTable"`, warna `indexed=`), diuji oleh `detects_warnings_for_unpreserved_ooxml_parts`.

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

- **Lulus (LibreOffice `26.8.3.1`):**
  - `optional_libreoffice_soffice_oracle` (`core/arunika-grid/tests/finance_functions.rs`) diperbaiki agar mengonversi ke `out_dir` terpisah (menghindari file-lock Windows saat menimpa input) dan membandingkan langsung 8 rumus hasil hitung ulang LibreOffice Calc (`SUM`, `100*10%`, `ROUNDUP`, `ROUNDDOWN`, `SUMIFS`, `DATE`, `EOMONTH`, `ROUND(PMT(...), 2)`) terhadap Arunika dengan toleransi `< 1e-9` — **semua lulus**.
  - Ekspor laporan keuangan sintetis (`#,##0.00_);(#,##0.00)`, `yyyy-mm-dd`, header `#1F4E79`, baris total `BorderStyle::Double`, lebar kolom `210`/`160`/`150 px`) dikonversi lewat `soffice --headless --convert-to pdf` dan diperiksa secara visual: **0 `####`, 0 angka terpotong, border ganda dan format kurung negatif tampil tepat** (`2024-02-29` kabisat dan total `200,000,000.70` cocok).
