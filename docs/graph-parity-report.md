# Laporan Paritas Knowledge Graph Arunika vs Graphify

Branch: `feat/graph-parity`
Tanggal: 2026-12-21

## Baseline Awal (Item 0 — HEAD `af1b8562`)

Set evaluasi sintetis: `core/arunika-tool-runtime/tests/fixtures/graph-eval/`
- 12 berkas kode Tier 1 (`rust_app` 4, `py_app` 3, `ts_app` 3, `js_app` 2)
- 12 dokumen akuntansi fiktif (`.md`, `.csv`, `.docx`, `.xlsx`; 3 `.docx` dan 2 `.xlsx` dihasilkan dari `docs/generated_docs.json` via `arunika_docs` dan `arunika_grid`)
- `expected_edges.json`: 25 edge ditulis tangan (`imports`: 9, `calls`: 11, `inherits`: 5)
- `questions.json`: 32 pertanyaan (16 kode, 16 dokumen)

Hasil `cargo test -p arunika-tool-runtime --test graph_eval -- --nocapture`:

| Metrik | Baseline (Item 0) |
| --- | --- |
| Berkas / Node / Edge | 24 / 47 / 32 |
| Node yatim / Klaster | 12 / 16 |
| Waktu build | 207.0 ms |
| `imports` precision / recall | 0.778 / 0.778 (tp=7, got=9, exp=9) |
| `calls` precision / recall | 0.000 / 0.000 (tp=0, got=0, exp=11) |
| `inherits` precision / recall | 0.000 / 0.000 (tp=0, got=0, exp=5) |
| `recall@k` kode / dokumen | 1.000 (16/16) / 0.250 (9/36) |
| Efisiensi konteks (`tool_chars / raw_chars`) | 26674 / 18431 (**1.45x**) |

(Bagian lengkap laporan akan diisi setelah seluruh item selesai.)
