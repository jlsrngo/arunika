# Laporan Paritas Knowledge Graph Arunika vs Graphify

Branch: `feat/graph-parity` (dari `main` di `af1b8562`)
Tanggal: 2026-12-21
Platform verifikasi: Windows (PowerShell 5.1, `cargo test` profil debug)

## 1. Tabel Penerimaan F1–F6

| Fungsi | Status | Bukti Tes | Angka Ukur |
| --- | --- | --- | --- |
| **F1** Graph workspace (kode + dokumen) queryable & tersimpan antar-sesi | **Setara** | `graph::tools::tests::graph_builds_incrementally_clusters_paths_affected_and_exports_wiki`, `graph_api::tests::graph_api_rebuild_query_and_export_roundtrip` | 24 berkas → 53 node, 62 edge, cache fragmen di `.arunika/graph-cache/`, build ulang inkremental 3/3 reused (0 reparsed) |
| **F2** Parsing kode AST `tree-sitter` lokal + resolusi lintas-file (`calls`, `imports`, `inherits`, `mixes_in`) | **Setara** | `graph_eval_metrics_report`, `graph::ast::tests::*`, `cargo check -p arunika-tool-runtime --no-default-features` | Tier 1 (Rust, Python, TS, TSX, JS) + Tier 2 (Go, Java, C, C++, C#, Ruby, PHP; semua berlisensi MIT) selesai & fallback regex tetap kompilasi; `imports` P=1.000 / R=1.000, `inherits` P=1.000 / R=1.000, `mixes_in` P=1.000 / R=1.000, `calls` P=0.733 / R=1.000 |
| **F3** Deteksi hub (`god_nodes`) dan clustering komunitas | **Setara** | `graph::louvain::tests::louvain_beats_mixed_folder_assignment_and_stays_fast_at_2000_nodes`, `graph::schema_tests::item_1b_filters_noise_links_series_disambiguates_and_groups_orphans` | Louvain + split komponen terhubung: 2000 node / 4020 edge, `q_folder=0.001` → `q_louvain=0.997` (delta `+0.995`), waktu **19.7–20.4 ms** (< 200 ms); node yatim dikelompokkan ke klaster `"Tanpa relasi"` |
| **F4** Query, path, explain + lookup terse (`def`, `callers`, `callees`, `importers`, `outline`, `tests`) | **Setara** | `graph::tools::tests::graph_builds_incrementally_clusters_paths_affected_and_exports_wiki`, `graph_eval_metrics_report` | 9 tool terdaftar di `arunika-tool-runtime/src/lib.rs`: `graph_query` (subgraph terbatas `budget`/`depth`), `graph_lookup`, `graph_neighbors`, `graph_god_nodes`, `graph_stats`, `graph_path`, `graph_affected`, `graph_explain`, `graph_report` |
| **F5** Penanda kepercayaan (`extracted`/`inferred`), asal (`parser`/`resolver`/`llm`/`manual`), bukti, & kepercayaan jalur = hop terlemah (tanpa embedding/vector store) | **Setara** | `graph::schema_tests::migrates_v1_graph_and_computes_weakest_hop_confidence`, `pages::knowledge::model::tests::parse_graph_snapshot_supports_v1_defaults_and_v2_metadata`, `graph::semantic::tests::disabled_switch_sends_zero_calls_and_bad_evidence_is_dropped` | `GRAPH_SCHEMA_VERSION = 2` + `arunika_version`, migrasi otomatis v1 → v2, `shortest_path_with_confidence` mengembalikan kepercayaan tiap hop & hop terlemah; tanpa embedding/vector store |
| **F6** Agent diarahkan memakai graph + pembaruan inkremental otomatis + keluaran `graph.json`, `GRAPH_REPORT.md`, `graph.html` | **Setara** | `session::agent_turn::context::graph_context_tests::graph_guidance_and_summary_respect_budgets_and_stay_stable`, `graph::tools::tests::graph_builds_incrementally_clusters_paths_affected_and_exports_wiki`, `session::watcher::tests::test_watcher_baseline_and_new_file_ingestion` | `<graph_guidance>` statis (≤ 600 char) & `<workspace_graph>` stabil (≤ 800 char) aktif; `graph.json`, `GRAPH_REPORT.md`, `graph.html` (tanpa URL eksternal) dihasilkan tiap build; refresh otomatis ter-debounce (3 dtk) dipicu saat open folder, dokumen baru & edit in-place di `watcher.rs`, `write_file_with_origin`, `desktop.rs` (`handle_write_file`/`handle_write_excel`), dan `CenterPanelEvent::FileSaved` |

### Tambahan di luar F1–F6
- **Item 1B (Ruang lingkup pemindaian & seri):** `WorkspaceIgnore` + `is_ignored_temp_or_internal_path` dipindah ke `arunika-contracts/src/ignore.rs` agar tidak ada dependensi terbalik; file kunci Office (`~$*`, `.~lock*`), temp (`*.tmp`, `*.bak`), folder berawalan `.`, dan daftar file internal aplikasi (`knowledge.json`, `tasks.json`, `governance.json`, `telegram_dispatches.json`, dll.) disaring; file seri bulanan di folder sama dirangkai lewat edge `same_series` (`inferred`, `resolver`); nama duplikat diberi akhiran folder induk (`ORDER.txt · arsip/2026`); yatim dikumpulkan ke satu klaster `"Tanpa relasi"`.
- **Item 3 (Rasional & sitasi):** Komentar `NOTE:`, `WHY:`, `HACK:`, `DECISION:` menjadi node `kind: "rationale"` + edge `explains` (`extracted`); sitasi `ADR-<n>`/`RFC <n>` menjadi edge `cites` (`inferred`).
- **Item 8 (Catatan manual):** Node aktif di `.arunika/knowledge.json` menjadi `kind: "note"`, edge manual menjadi `extracted`/`manual`; node nonaktif dan `main-ai-node`/`arunika-rulebook` dilewati.
- **Item 9 (Semantik dokumen opt-in):** Modul `graph/semantic.rs` selesai & diuji dengan stub (default `graph_semantic_enabled: false`, nol panggilan saat mati, verifikasi substring `evidence`, normalisasi `"PT Maju Jaya"` = `"Maju Jaya, PT"`, cache hash, batas 8000 char/chunk, 200 dok, 1.5M char), rute `/api/graph/config`, `/api/graph/semantic/preview`, `/api/graph/semantic/run` (endpoint LLM default dari `arunika.json` / local CLI bridge; HTTP 403 `sentBytes: 0` saat mati), `/api/graph/semantic/clear`, serta kontrol UI (toggle, pratinjau jumlah file & karakter, tombol Jalankan Ekstraksi, dan tombol Hapus hasil semantik) di Pengaturan Ruang Kerja > Umum (`ws_settings`).
- **Item 10 (UI Knowledge):** Legenda solid (`extracted`) vs putus-putus (`inferred`), tampilan `confidence · origin · evidence` di edge masuk & keluar, `effective_label()` untuk nama duplikat, ringkasan statistik (`Orphans`, `Ambiguous`, `Truncated`, `algo`), tombol ekspor `GRAPH_REPORT.md` & `graph.html` (`POST /api/graph/export-html`). Seluruh I/O tetap async/off-UI-thread.

## 2. Daftar Commit (`feat/graph-parity`, di atas `af1b8562`)

| Hash | Ringkasan |
| --- | --- |
| `3dabc0ab` | `test(graph): add graph-eval fixtures and baseline metrics (Item 0)` |
| `24b4c1ef` | `feat(graph): add schema v2 edge confidence, origin, evidence, and v1 migration (Item 1)` |
| `c1e277c9` | `feat(graph,contracts): share WorkspaceIgnore, link same_series, disambiguate labels, group orphans (Item 1B)` |
| `f997f52d` | `feat(graph): add tree-sitter AST Tier 1, cross-file resolver, fragment cache, rationale and citations (Item 2, Item 3)` |
| `dad5a066` | `feat(graph): add bounded subgraph query, lookup/stats tools, Louvain, exports, manual notes, and opt-in semantic extraction (Items 4, 5, 7, 8, 9)` |
| `cdc51624` | `feat(llm): inject static graph_guidance and stable workspace_graph summary (Item 6)` |
| `275583dd` | `feat(engine): debounce graph refresh on file watch/open and expose graph config/export routes (Item 6, Item 10)` |
| `49f3c980` | `feat(ui): render inferred dashed edges, origin/evidence metadata, and health stats in Knowledge graph (Item 10)` |
| `de8ee0ba` | `fix(ui): resolve center discard borrow and complete Knowledge outgoing metadata and HTML export button (Item 10)` |

## 3. Metrik Sebelum → Sesudah

### A. Set Evaluasi `graph-eval` (24 berkas, 25 expected edges, 32 pertanyaan)

| Metrik | Baseline (Item 0) | Sesudah AST Tier 1 + Resolver (Item 2–9) | Dengan Semantic Stub (Item 9) |
| --- | --- | --- | --- |
| Berkas / Node / Edge | 24 / 47 / 32 | 24 / 53 / 62 | +9 entitas, +48 edge LLM |
| Node yatim | 12 | 5 | 0 (dokumen: 5 → 0) |
| Klaster | 16 | 12 | — |
| Waktu build (`graph_eval`) | 207.0 ms | 89.8–138.0 ms | — |
| `imports` precision / recall | 0.778 / 0.778 (7/9) | **1.000 / 1.000** (9/9) | — |
| `calls` precision / recall | 0.000 / 0.000 (0/11) | **0.733 / 1.000** (tp=11, got=15, exp=11) | — |
| `inherits` precision / recall | 0.000 / 0.000 (0/5) | **1.000 / 1.000** (3/3) | — |
| `mixes_in` precision / recall | — | **1.000 / 1.000** (2/2) | — |
| `recall@k` kode | 1.000 (16/16) | 1.000 (16/16) | — |
| `recall@k` dokumen | 0.250 (9/36) | 0.250 (9/36) | **0.889–0.972** (terakhir: 0.917 / 33/36) |
| Efisiensi konteks (`tool_chars / raw_chars`) | 26674 / 18431 (**1.45x**) | 49234 / 18491 (**2.66x**; turun dari 119314 / 6.47x setelah pemadatan output) | — |

*Catatan presisi `calls` (0.733):* 4 edge ekstra yang ditemukan AST tidak ditulis di `expected_edges.json` (`report.js::render -> utils.js::prefix`, `invoice.rs::calculate_total -> pricing.rs::compute_tax`, `ledger.test.ts::verifyLedgerSheet -> ledger.ts::LedgerSheet`, `ledger.test.ts::verifyLedgerSheet -> ledger.ts::toSummary`). Sesuai aturan, `expected_edges.json` **tidak** disetel agar lulus.

*Catatan rasio konteks:* pada fixture sintetis kecil (`raw_chars=18491`), seluruh 32 respons JSON subgraph digabung sehingga rasio > 1x; efisiensi baru terlihat jelas pada workspace nyata dengan berkas berukuran ratusan baris.

### B. Fixture Item 1B (peniru screenshot)
- File uji yang disaring: `~$REKAP 9-2026.xlsx`, `.~lock.memo.docx#`, `temp.tmp`, `backup.bak`, `knowledge.json`, `tasks.json`, `governance.json`, `telegram_dispatches.json`, `.arunika/knowledge.json`, `.arunaki/arunaki.json` (10 file noise → **0 node**).
- Hasil sesudah Item 1B: `nodes=8`, `edges=3` (`same_series` berantai pada 4 CSV `REKAP`), `orphans=4 (50%)`, `clusters=3` (1 klaster `"Tanpa relasi"` berisi 4 node yatim + 2 node `ORDER.txt` terdisambiguasi menjadi `ORDER.txt · arsip/2025` dan `ORDER.txt · arsip/2026`).
- Sebelum Item 1B (dari laporan/screenshot pengguna): 27 node, 4 edge, 20 klaster (dengan file kunci Office, file internal, dan seri terpisah).

### C. Benchmark Louvain (Item 5)
- Fixture sintetis 2000 node, 4020 edge, 20 komunitas sejati vs partisi folder campur (5 bucket):
  - `q_folder = 0.001`
  - `q_louvain = 0.997` (delta `+0.995`, memenuhi syarat ≥ +0.05)
  - Waktu: **19.7–20.4 ms** (memenuhi syarat < 200 ms)

### D. Dampak Build `tree-sitter` & Isolasi `no-engine`
- Versi & lisensi crate yang ditambahkan (di balik feature default `graph-ast` pada `arunika-tool-runtime`):
  - Tier 1: `tree-sitter = 0.25.10`, `tree-sitter-rust = 0.24.0`, `tree-sitter-python = 0.25.0`, `tree-sitter-typescript = 0.23.2`, `tree-sitter-javascript = 0.25.0` (semua MIT)
  - Tier 2: `tree-sitter-go = 0.25.0`, `tree-sitter-java = 0.23.5`, `tree-sitter-c = 0.24.1`, `tree-sitter-cpp = 0.23.4`, `tree-sitter-c-sharp = 0.23.5`, `tree-sitter-ruby = 0.23.1`, `tree-sitter-php = 0.24.2` (semua MIT)
  - Transitif: `tree-sitter-language = 0.1.9` (MIT), `streaming-iterator = 0.1.9` (MIT OR Apache-2.0)
- `cargo tree -p arunika-ui --no-default-features --features no-engine | Select-String "tree-sitter"` → **0 hasil** (jalur cepat UI tidak menarik `tree-sitter`).
- `cargo check -p arunika-tool-runtime --no-default-features` → lulus (2m44s dingin/semi-dingin setelah ganti feature).
- **Belum diukur:** waktu build bersih penuh dan delta ukuran binary `--release` sebelum vs sesudah `tree-sitter`.

## 4. Hasil Tes per Crate

| Perintah | Hasil |
| --- | --- |
| `cargo test -p arunika-contracts` | **13 passed, 0 failed** |
| `cargo test -p arunika-tool-runtime --lib graph::` | **11 passed, 0 failed** |
| `cargo test -p arunika-tool-runtime --test graph_eval` | **2 passed, 0 failed** |
| `cargo check -p arunika-tool-runtime --no-default-features` | **OK (exit 0)** |
| `cargo test -p arunika-llm-runtime --lib graph_context_tests` | **1 passed, 0 failed** |
| `cargo test -p arunika-engine --lib graph_api::` | **1 passed, 0 failed** |
| `cargo test -p arunika-engine --lib session::watcher::` | **1 passed, 0 failed** |
| `cargo test -p arunika-ui --lib --no-default-features --features no-engine` | **61 passed, 1 failed** (kegagalan pra-eksis pada `panels::center::tests::middle_click_on_tab_closes_only_target_tab` dari `52f0493d`, di luar cakupan graph) |

Catatan lingkungan: pengujian dilakukan di Windows, bukan Linux (tidak ada kendala GTK). Full `cargo test --workspace` tidak dijalankan sesuai aturan pengujian terfokus per crate.

## 5. Klaim Graphify (Terverifikasi vs Belum Diverifikasi)

| Klaim | Status | Sumber |
| --- | --- | --- |
| Graphify memakai `tree-sitter` untuk parsing AST lokal tanpa LLM | Terverifikasi (ringkasan web) | `https://github.com/Graphify-Labs/graphify` |
| Edge diberi label kepercayaan `EXTRACTED`, `INFERRED`, `AMBIGUOUS` (dengan `confidence_score` & `also_seen`) | Terverifikasi (ringkasan web) | `https://github.com/Graphify-Labs/graphify` |
| Menggunakan clustering komunitas (Leiden) + flag `--cluster-only` / `--resolution` dan `god-node` | Terverifikasi (ringkasan web) | `https://github.com/Graphify-Labs/graphify` |
| Menyediakan query subgraph terbatas anggaran (`--budget`), `path`, `explain`, `affected` | Terverifikasi (ringkasan web) | `https://github.com/Graphify-Labs/graphify` |
| Baris kode eksak & angka spesifik dari `BENCHMARKS.md` (LOCOMO, LongMemEval, ERPNext) dan isi detail `SKILL.md` | **Belum diverifikasi** (hanya terlihat ringkasan pencarian, tidak mengunduh berkas mentah repositori) | — |

## 6. Yang Belum Terukur
- Kualitas ekstraksi semantik dokumen menggunakan LLM nyata (API key nyata; baru diuji dengan stub deterministik).
- Dampak nyata `<graph_guidance>` dan tool `graph_*` terhadap jumlah token & akurasi perilaku agen di sesi multi-turn nyata.
- Waktu build bersih penuh dan delta ukuran binary `--release` sebelum vs sesudah penambahan `tree-sitter`.
- Pengujian skala besar 1000–5000 berkas nyata untuk menguji ambang waktu build 5 detik.

## 7. Keputusan yang Diambil
- **Feature gate `graph-ast`:** default aktif di `arunika-tool-runtime`, dengan fallback regex saat feature mati atau AST gagal/timeout/melebihi 1 MB.
- **Berbagi aturan ignore:** memindahkan `WorkspaceIgnore` dan `is_ignored_change_path` ke `arunika-contracts/src/ignore.rs` (plus `is_ignored_temp_or_internal_path` untuk graph agar file `.py`/`.sh` tetap bisa diindeks di graph namun file lock/internal selalu disaring).
- **Clustering `auto`:** `finalize_graph_analysis_with_algo` menjalankan Louvain + pemecahan komunitas terputus; dipakai otomatis bila modularitas naik ≥ 0.05 dibanding folder dan waktu < 200 ms, serta dapat dipaksa lewat `cluster_algo` di `.arunika/graph.config.json`.
- **Anggaran `graph_query`:** output node/edge dipadatkan (kunci pendek `s`/`t`/`k`/`c`, tanpa `summary` penuh) agar tetap di bawah batas karakter `budget`.
- **Batas file default:** dinaikkan ke 1000 (`config::DEFAULT_MAX_FILES`, maks 5000); belum diturunkan kembali karena benchmark 1000 file nyata belum dijalankan.
- **Daftar file internal aplikasi:** disusun dari grep `.join("*.json")` di seluruh `core/` (`knowledge.json`, `tasks.json`, `governance.json`, `telegram_dispatches.json`, `graph*.json`, `arunika.json`, `arunaki.json`, dll.).
- **Yang sengaja tidak diadopsi dari Graphify:** server MCP lokal/hosted, instalasi skill/hook untuk asisten lain, transkripsi audio/video, introspeksi PostgreSQL, Terraform, dan Leiden penuh (diganti Louvain + pemecahan komponen terhubung). Alasan: di luar fungsi dasar atau Arunika sudah memanggil tool secara in-process.

## 8. Butir yang Sebagian / Dilewati beserta Penyebabnya
Seluruh tindak lanjut sebelumnya (grammar Tier 2, pemisahan relasi `mixes_in`, trigger refresh watcher edit in-place / write / UI Save, serta rute LLM semantik + toggle/pratinjau UI Pengaturan Ruang Kerja) **telah diselesaikan** pada commit tindak lanjut di branch `feat/graph-parity`.
Sisa yang belum terukur: kualitas ekstraksi LLM nyata dengan API key aktif, benchmark build `--release` (waktu bersih & ukuran binary sebelum vs sesudah `tree-sitter`), dan pengujian skala 1000–5000 berkas nyata.
Temuan di luar cakupan: tes pra-eksis `panels::center::tests::middle_click_on_tab_closes_only_target_tab` (dari `52f0493d`) gagal karena selector `NamedInteger("ctab", 0)` terdaftar sebagai nested path, bukan leaf ID.
