# Laporan Progres & Rencana Migrasi UI ke Pure-Rust GPUI

**Tanggal:** 2026-12-19  
**Branch:** `main` (PR `#1` sudah di-merge pada `255942bf`)  
**Status Saat Ini:** Seluruh Batch 1–18 selesai & terverifikasi hijau penuh (`cargo test --workspace` 315/315 lulus across 13 crates, 0 error, Strict Flat & zero-comment audit lulus, cutover selesai).

---

## 1. Cara Kerja Migrasi

1. **Alur Kerja per Batch Kecil (`implement -> test -> commit & push`):**
   - Setiap perubahan dipecah sekecil mungkin (**1 panel atau 1 bagian = 1 batch**), dikerjakan di branch `feature/gpui-ui` pada worktree terpisah (`E:\ARUNAKI-gpui`) agar `main` tidak terganggu.
   - Setelah implementasi selesai, dijalankan verifikasi crate terkait melalui `scripts/gate-plan.mjs` (`cargo test -p arunika-ui` untuk perubahan di `core/arunika-ui/**`), lalu di-commit dan di-push sebelum lanjut ke batch berikutnya.
   - Selama proses migrasi, UI lama (`apps/` dan `src-tauri/`) dibekukan (*bug fixes only*); semua UI baru masuk ke `core/arunika-ui`.
2. **Arsitektur Runtime (In-Process, Tanpa WebView):**
   - UI desktop ditulis dalam Pure-Rust menggunakan **GPUI + gpui-component** melalui crate `gpui-kit` (backend `gpui-fast`, tanpa WebView2/HTML/CSS/JS).
   - `core/arunika-ui` adalah **leaf crate** (tidak ada crate lain yang bergantung padanya) dan tidak boleh menyimpan logika engine, LLM, tool, atau dokumen.
   - Komunikasi ke `arunika-engine` dilakukan langsung secara **in-process** (pemanggilan fungsi Rust + `broadcast::Receiver` untuk event stream), menggantikan panggilan HTTP/SSE ke `127.0.0.1:4096`.
3. **Aturan Desain & Kode:**
   - **Strict Flat (`docs/DESIGN.md`):** Tidak memakai shadow (`shadow: false`), tidak memakai gradient, dan tidak menaruh literal hex warna di view. Seluruh warna diambil dari `cx.theme()` yang sumbernya terpusat di `core/arunika-ui/themes/arunika.json` (Light & Dark, aksen `#cf6613` / hover `#b8580f`).
   - **Tanpa Komentar Kode (`AGENTS.md`):** Dilarang menulis komentar (`//`, `/* */`, `///`, `//!`) di seluruh kode aplikasi (`core/**`).

---

## 2. Daftar Batch yang Disepakati

| Batch | Topik / Panel | Sumber Legacy (`apps/` / `src-tauri/`) | Target Rust | Status |
| --- | --- | --- | --- | --- |
| **Batch 1** | Dokumentasi arsitektur, desain GPUI, audit & aturan agen | `docs/*`, `AGENTS.md` | `docs/DESIGN.md`, `docs/ARCHITECTURE.md`, `docs/AUDIT-GUIDE.md`, `AGENTS.md` | **Selesai** (`98245823`) |
| **Batch 2** | Scaffold crate UI, tema flat, & aturan diff-aware gate | `apps/src/index.css` | `core/arunika-ui/{Cargo.toml,src/main.rs,themes/arunika.json}`, `Cargo.toml`, `scripts/gate-plan.mjs` | **Selesai** (`255942bf`) |
| **Batch 3** | API in-process `arunika-engine` (session, chat, files, settings, event bus) | HTTP client ke `:4096` | `core/arunika-engine/src/*` | **Selesai** |
| **Batch 4** | Shell layout utama (`TitleBar`, `DockArea`, `ActivityBar`, `StatusBar`) | `UnifiedWorkstationPage.tsx`, `WorkstationActivityBar.tsx`, `CenterStatusBar.tsx` | `core/arunika-ui/src/shell/*` | **Selesai** |
| **Batch 5** | Panel kiri: File Explorer & Recent Canvases + Connect Folder | `WorkstationLeftExplorer.tsx`, `ExplorerRecentCanvases.tsx`, `ConnectFolderModal.tsx` | `core/arunika-ui/src/panels/explorer/*` | **Selesai** |
| **Batch 6** | Panel kiri: Workspace Search & Quick Open | `WorkspaceSearchPanel.tsx`, `SearchSectionModal.tsx`, `QuickOpenFileModal.tsx` | `core/arunika-ui/src/panels/search/*` | **Selesai** |
| **Batch 7** | Panel kiri: Source Control | `SourceControlPanel.tsx`, `ExplorerSourceControl.tsx` | `core/arunika-ui/src/panels/source_control/*` | **Selesai** |
| **Batch 8** | Panel kiri & view: SOP Playbook + Folder Ingestion | `SopPlaybookPanel.tsx`, `SopPlaybookCenterView.tsx`, `FolderIngestionBanner.tsx` | `core/arunika-ui/src/panels/sop/*` | **Selesai** |
| **Batch 9** | Panel kanan: Chat Panel, input, mentions/slash commands, question card | `WorkstationRightChat.tsx`, `chat/*`, `QuestionPromptCard.tsx` | `core/arunika-ui/src/panels/chat/*` | **Selesai** |
| **Batch 10** | Panel tengah: Tab bar, breadcrumbs, editor teks, & split diff viewer | `WorkstationCenterPanel.tsx`, `tabs/*` | `core/arunika-ui/src/panels/center/*` | **Selesai** |
| **Batch 11** | Halaman Settings | `SettingsPage.tsx` | `core/arunika-ui/src/pages/settings/*` | **Selesai** |
| **Batch 12** | Halaman Knowledge | `KnowledgePage.tsx` | `core/arunika-ui/src/pages/knowledge/*` | **Selesai** |
| **Batch 13** | Halaman History & Tasks Board | `HistoryPage.tsx`, `TasksBoardPage.tsx` | `core/arunika-ui/src/pages/{history,tasks}/*` | **Selesai** |
| **Batch 14** | Viewer: Spreadsheet / Grid (read-only) | `SpreadsheetViewer.tsx`, `grid/GridRenderer.tsx` | `core/arunika-ui/src/viewers/grid.rs` | **Selesai** |
| **Batch 15** | Viewer: Word Document (read-only) | `WordViewer.tsx` | `core/arunika-ui/src/viewers/word.rs` | **Selesai** |
| **Batch 16** | Viewer: Presentation Deck (read-only) | `DeckViewer.tsx` | `core/arunika-ui/src/viewers/deck.rs` | **Selesai** |
| **Batch 17** | Viewer: PDF (read-only) | `PdfViewer.tsx` | `core/arunika-ui/src/viewers/pdf.rs` | **Selesai** |
| **Batch 18** | Cutover: jadikan `arunika-ui` binary utama & hapus `apps/` + `src-tauri/` | `apps/**`, `src-tauri/**` | `Cargo.toml`, `scripts/gate-plan.mjs` | **Selesai** |

---

## 3. Pekerjaan yang Sudah Dikerjakan Sejauh Ini

### Batch 1 — Dokumentasi & Rencana Migrasi (`98245823`)
- Menulis ulang `docs/DESIGN.md` untuk target GPUI + gpui-component (mapping token CSS ke `ThemeColor`, aturan Strict Flat).
- Memperbarui `docs/ARCHITECTURE.md` (prinsip pure-Rust UI, tabel crate, DAG ketergantungan `arunika-ui` → `arunika-engine`, dan rencana migrasi §5).
- Memperbarui `docs/AUDIT-GUIDE.md`, `AGENTS.md`, dan `docs/README.md`.

### Batch 2 — Scaffold `core/arunika-ui` & Tema Flat (`49a90805`)
- **`Cargo.toml` & `Cargo.lock`:** Mendaftarkan `core/arunika-ui` ke workspace Cargo dengan `gpui-kit = "1"` (`default-features = false`, fitur `gpui-fast`, `component`, `assets`).
- **`core/arunika-ui/src/main.rs`:** Window minimal GPUI (`Workstation`) yang menginisialisasi `gpui_kit`, memuat `themes/arunika.json`, dan menyertakan unit test validasi tema (`arunika_theme_parses_flat_with_all_declared_colors_mapped`).
- **`core/arunika-ui/themes/arunika.json`:** Tema `Arunika Dark` & `Arunika Light` (`shadow: false`, `radius: 6`, `radius.lg: 8`, aksen `#cf6613` / hover `#b8580f`).
- **`scripts/gate-plan.mjs` & `docs/AUDIT-GUIDE.md`:** Menambahkan aturan `core/arunika-ui/` → `cargo test -p arunika-ui`.
- **Toolchain Lokal:** Update Rust stable `1.99.1` → `1.100.1` karena `gpui-kit 1.0.0` membutuhkan API Rust 1.100 (`DropGuard` dan `trim_prefix`).

### Batch 3 — API In-Process `arunika-engine`
- Menambahkan modul [`core/arunika-engine/src/api.rs`](core/arunika-engine/src/api.rs) dengan DTO bertipe dan method langsung pada `EngineRuntime`:
  - **Event Bus:** `subscribe_events()` (`broadcast::Receiver<Value>`), `emit_engine_event()`.
  - **Session & Chat:** `list_sessions`, `create_session`, `get_session`, `rename_session`, `delete_session`, `fork_session`, `revert_session`, `unrevert_session`, `list_session_children`, `list_session_messages`, `get_session_canvases`, `get_session_todos`, `get_session_diffs`, `active_run_ids`, `switch_session_model`, `abort_session`, `enqueue_session_inbox`, `send_prompt`, `summarize_session`, `list_commands`, `list_pending_questions`, `reply_question`, `reject_question`, `list_pending_permissions`, `reply_permission`.
  - **Files & Search (workspace-sandboxed):** `active_workspace_root`, `set_active_workspace_root`, `list_directory`, `folder_tree`, `read_file`, `write_file`, `find_files`, `find_text`, `compute_workspace_diffs`, `revert_workspace_file`, `accept_workspace_file`.
  - **Settings & Dispatch:** `read_settings`, `write_settings`, `patch_settings` (`merge_json_patch`), `default_model_ref`, serta `dispatch_local` untuk fallback route lokal berbasis instance tanpa TCP `:4096`.
- Memfaktorkan helper bersama di `files.rs`, `desktop.rs`, dan `lib.rs` (sekaligus memperbaiki `let app = Router::new()` di `build_router_with_runtime`).

### Batch 4 — Shell Layout Utama & Optimasi Runtime/Build
- Memecah `core/arunika-ui` menjadi library + binary (`src/lib.rs`, `src/main.rs`) dengan ketergantungan `arunika-engine` memakai `default-features = false` agar router HTTP `arunika-doc-routes` tidak ikut dikompilasi ke binary UI native.
- Menambahkan [`core/arunika-ui/src/engine_bridge.rs`](core/arunika-ui/src/engine_bridge.rs) (shared multi-thread Tokio runtime worker agar UI thread GPUI 60/120Hz tidak pernah terblokir I/O) + listener `broadcast::Receiver<Value>` berbasis event tanpa timer polling.
- Menambahkan [`core/arunika-ui/src/theme.rs`](core/arunika-ui/src/theme.rs) (`apply_arunika_theme`, `toggle_theme_mode`, `tabular_nums` OpenType `tnum`) dan [`core/arunika-ui/src/shell/`](core/arunika-ui/src/shell/mod.rs) (`TitleBar` flat tanpa gradien, `ActivityBar` 48px + badge `tnum`, `DockArea` 3-region via `DockSkin`, `StatusBar`, serta keybinding `ctrl-b`, `ctrl-j`, `ctrl-shift-l`).

### Batch 5 — Panel Kiri File Explorer, Recent Canvases, & Connect Folder
- Menambahkan helper sandboxed `create_directory`, `rename_workspace_path`, dan `delete_workspace_path` di [`core/arunika-engine/src/api.rs`](core/arunika-engine/src/api.rs) dengan penjagaan `contains_path`.
- Membangun [`core/arunika-ui/src/panels/explorer/model.rs`](core/arunika-ui/src/panels/explorer/model.rs) (`parse_tree_nodes`, `flatten_visible_rows`, `parse_recent_canvases`, `format_canvas_title`) dan [`core/arunika-ui/src/panels/explorer/mod.rs`](core/arunika-ui/src/panels/explorer/mod.rs) (`ExplorerPanel` berbasis `uniform_list` tervirtualisasi, buat file/folder, rename, konfirmasi hapus inline, refresh, Recent Canvases top 5, serta native OS folder picker via `cx.prompt_for_paths` + input path Connect Folder).
- Menghubungkan `ExplorerPanel` ke `LeftSidebarHost` & event `file.edited` di [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 6 — Panel Kiri Workspace Search & Quick Open
- Membangun [`core/arunika-ui/src/panels/search/model.rs`](core/arunika-ui/src/panels/search/model.rs) (`group_text_matches`, `flatten_search_rows`, `filter_quick_open_entries`, `filter_session_entries`) dan [`core/arunika-ui/src/panels/search/mod.rs`](core/arunika-ui/src/panels/search/mod.rs):
  - `WorkspaceSearchPanel`: pencarian teks & nama file workspace ter-debounce 160ms pada worker thread `EngineBridge`, toggle Match Case (`Aa`), grup match per file yang dapat di-collapse dalam `uniform_list` tervirtualisasi, dan buka file langsung pada baris match.
  - `QuickOpenModal`: overlay flat (`overlay` + `popover` + border hairline tanpa shadow) dengan mode **Files (`Ctrl+P`)** dan **Sessions (`Ctrl+K`)**, ranking file terbaru & prefix match, serta navigasi keyboard `Up`/`Down`/`Enter`/`Escape`.
- Menambahkan tombol Quick Open di `TitleBar` serta keybinding `ctrl-p`, `ctrl-k`, `ctrl-shift-f`, `escape`, `up`, `down` di [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 7 — Panel Kiri Source Control / Document Changes
- Membangun [`core/arunika-ui/src/panels/source_control/model.rs`](core/arunika-ui/src/panels/source_control/model.rs) (`count_line_delta` berbasis LCS & `parse_workspace_diffs`) serta [`core/arunika-ui/src/panels/source_control/mod.rs`](core/arunika-ui/src/panels/source_control/mod.rs):
  - `SourceControlPanel`: membaca perubahan dokumen via `EngineRuntime::compute_workspace_diffs` off-thread, merender daftar item dalam `uniform_list` tervirtualisasi dengan badge `N`/`M` (memakai token `cx.theme().primary` & `secondary`, nol hex literal), delta baris `tnum`, serta aksi **Discard Changes** (`revert_workspace_file`) dan **Accept Baseline** (`accept_workspace_file`).
- Menghubungkan `SourceControlPanel` ke `LeftSidebarHost`, badge count `ActivityBar`, serta event `file.edited` di [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 8 — Panel Kiri & Studio SOP Playbooks + Folder Ingestion
- Membangun [`core/arunika-ui/src/panels/sop/model.rs`](core/arunika-ui/src/panels/sop/model.rs) (`SopPlaybookDef`, `DetectedDocumentItem`, `ReconcileAuditSummary`, `ExecutiveKpiSummary`, `format_idr`, helper in-process `dispatch_json`) serta [`core/arunika-ui/src/panels/sop/mod.rs`](core/arunika-ui/src/panels/sop/mod.rs):
  - `SopPlaybookPanel`: daftar SOP workspace + auto-generate dari folder, buat playbook baru, dan pembuka Studio (`3-Way Reconciliation` & `Executive Brief KPI`).
  - `FolderIngestionBanner`: memantau dokumen baru lewat `/api/desktop/folder-watch` berbasis event (`file.edited` & pergantian workspace), tombol **Ingest via SOP** & **Dismiss**.
  - `SopCenterView`: studio Playbook (edit/simpan/tambah step/eksekusi), 3-Way Reconciliation (`Cash & Bank` / `Procurement 3-Way`), dan Executive Brief KPI (`format_idr`, `tnum`).
- Menghubungkan ke `LeftSidebarHost`, `CenterWorkspaceHost`, dan `WorkstationShell` di [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 9 — Panel Kanan Chat Panel, Composer, & Question/Permission Cards
- Membangun [`core/arunika-ui/src/panels/chat/model.rs`](core/arunika-ui/src/panels/chat/model.rs) (`parse_ui_messages`, `parse_pending_questions`, `parse_pending_permissions`, `detect_at_mention_query`, `detect_slash_query`, `load_model_choices_from_settings`) dan [`core/arunika-ui/src/panels/chat/mod.rs`](core/arunika-ui/src/panels/chat/mod.rs):
  - `ChatPanel`: list pesan user/assistant + thinking toggle + tool execution steps, Question card interaktif (`reply_question` / `reject_question`), Permission card (`Allow Once` / `Always` / `Deny`), queued inbox counter, composer multi-line `TextareaState` dengan popup `@mention` file workspace & `/slash` commands dari `list_commands`, native file attachment picker, switcher model & reasoning effort, serta Abort turn (`abort_session`) dan Compact (`summarize_session`) seluruhnya in-process.
- Menghubungkan `ChatPanel` ke `RightChatHost` dan broadcast event `message.*` / `session.*` / `question.*` / `permission.*` di [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 10 — Panel Tengah (`CenterPanel`), Tab Bar, Breadcrumbs, Editor, & Split Diff Viewer
- Membangun [`core/arunika-ui/src/panels/center/model.rs`](core/arunika-ui/src/panels/center/model.rs) (`TabKind`, `classify_tab_kind`, `compute_split_diff` memakai `arunika_engine::diff::line_diff`, `breadcrumb_segments`) dan [`core/arunika-ui/src/panels/center/mod.rs`](core/arunika-ui/src/panels/center/mod.rs):
  - `CenterPanel`: Tab bar horizontal scrollable dengan dirty dot, close button, toggle word wrap, copy clipboard, Zen maximize toggle, breadcrumbs, dan save in-process (`Ctrl+S` → `EngineRuntime::write_file`).
  - Editor teks berbasis `EditorState` + `Editor` (`line_number(true)`, tracking cursor `Ln/Col`), `SplitDiffViewer` berdampingan dengan aksi Discard/Accept baseline, serta slot viewer `Grid`/`Word`/`Deck`/`Pdf` dan `SopCenterView`.
- Menghubungkan `CenterWorkspaceHost` dan seluruh event tab/file/diff/SOP di [`core/arunika-ui/src/shell/dock_host.rs`](core/arunika-ui/src/shell/dock_host.rs) & [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 11 — Halaman Settings (`SettingsPage`) & Shared `EngineBridge::dispatch_json`
- Menambahkan helper `EngineBridge::dispatch_json` di [`core/arunika-ui/src/engine_bridge.rs`](core/arunika-ui/src/engine_bridge.rs) dan mendelegasikan `panels/sop/model.rs` ke sana agar tidak ada duplikasi dispatch lokal.
- Membangun [`core/arunika-ui/src/pages/settings/model.rs`](core/arunika-ui/src/pages/settings/model.rs) & [`core/arunika-ui/src/pages/settings/mod.rs`](core/arunika-ui/src/pages/settings/mod.rs) dengan 6 tab penuh secara in-process:
  - **Model Providers:** CRUD provider, preset cepat (OpenAI/Anthropic/Google/Groq/OpenRouter/Ollama/Custom), fetch models, test koneksi, toggle active/disabled.
  - **Connection CLI:** Status & kuota `claude`, `codex`, `antigravity`, `opencode`, `kiro`, `groq`, harvest credentials, refresh, connect, ping bridge.
  - **Connection Apps:** Integrasi ArunikaZen ERP / POS (`pos-config`, `pos-detect`, `pos-test`).
  - **Office Automation:** 4 toggle preferensi otomasi (`autoOpenOffice`, `autoBackup`, `desktopNotification`, `smartCompaction`) persisten langsung lewat `EngineRuntime::patch_settings`.
  - **Messaging Apps:** Konfigurasi & verifikasi Telegram Bot Gateway (dengan native folder picker) + status WhatsApp Bridge.
  - **Account & License:** Profil workstation & account list (`/api/account`, `settings.account`).
- Menghubungkan `SettingsPage` ke rute `AppRoute::Settings` serta refresh daftar model `ChatPanel` di [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 12 — Halaman Knowledge (`KnowledgePage`)
- Membangun [`core/arunika-ui/src/pages/knowledge/model.rs`](core/arunika-ui/src/pages/knowledge/model.rs) & [`core/arunika-ui/src/pages/knowledge/mod.rs`](core/arunika-ui/src/pages/knowledge/mod.rs):
  - Visual Graph Canvas & virtualized `uniform_list` Directory view untuk node pengetahuan workspace (`Agent Core` + catatan + dokumen + URL sync).
  - Node Inspector kanan untuk edit judul/lokasi/konten/URL Google Sheets, toggle active prompt context, kelola relasi edge (`Link to Core` & hapus edge), hapus node, import file via OS picker, serta Sync URLs (`/api/knowledge*`).
- Menghubungkan `KnowledgePage` ke rute `AppRoute::Knowledge` di [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 13 — Halaman History (`HistoryPage`) & Tasks Board (`TasksBoardPage`)
- Membangun [`core/arunika-ui/src/pages/history/model.rs`](core/arunika-ui/src/pages/history/model.rs) & [`core/arunika-ui/src/pages/history/mod.rs`](core/arunika-ui/src/pages/history/mod.rs):
  - Filter `All` / `Active` / `Empty`, pencarian judul/direktori, grouping collapsible berbasis `uniform_list` tervirtualisasi, buka sesi langsung ke Chat, hapus dengan konfirmasi inline, serta cleanup empty sessions via `/api/session/cleanup-empty`.
- Membangun [`core/arunika-ui/src/pages/tasks/model.rs`](core/arunika-ui/src/pages/tasks/model.rs) & [`core/arunika-ui/src/pages/tasks/mod.rs`](core/arunika-ui/src/pages/tasks/mod.rs):
  - Kanban board 4 kolom (`Overdue`, `Today`, `In Progress`, `Upcoming`) + tampilan Completed History, tambah/edit/hapus tugas, toggle subtasks, lampiran file yang langsung membuka ke `CenterPanel`, persisten via `/api/tasks`.
- Menghubungkan `HistoryPage` & `TasksBoardPage` ke rute `AppRoute::History` & `AppRoute::Tasks` di [`core/arunika-ui/src/shell/mod.rs`](core/arunika-ui/src/shell/mod.rs).

### Batch 14 — Read-Only Spreadsheet / Grid Viewer (`GridViewer`)
- Menambahkan dependensi crate internal [`core/arunika-grid`](core/arunika-grid/Cargo.toml) ke [`core/arunika-ui/Cargo.toml`](core/arunika-ui/Cargo.toml).
- Membangun [`core/arunika-ui/src/viewers/grid.rs`](core/arunika-ui/src/viewers/grid.rs) (penampil **strictly read-only** tanpa ribbon/editor): parser `.xlsx`/`.xls` (`import_xlsx_bytes`) & `.csv`/`.tsv`, sheet switcher tabs, grid `uniform_list` tervirtualisasi dengan header kolom `A/B/C`, perataan angka & OpenType `tnum`, serta bar inspeksi sel read-only (nilai + formula).
- Menghubungkan `TabKind::Grid` ke `GridViewer` di [`core/arunika-ui/src/panels/center/mod.rs`](core/arunika-ui/src/panels/center/mod.rs).

### Batch 15 — Read-Only Word Document Viewer (`WordViewer`)
- Menambahkan dependensi crate internal [`core/arunika-word`](core/arunika-word/Cargo.toml) ke [`core/arunika-ui/Cargo.toml`](core/arunika-ui/Cargo.toml).
- Membangun [`core/arunika-ui/src/viewers/word.rs`](core/arunika-ui/src/viewers/word.rs) (penampil **strictly read-only** tanpa ribbon/editor): parser `.docx` (`import_docx_bytes`), kertas dokumen flat yang merender Heading 1–3, paragraf, bullet & numbered list, tabel berheader, equation, shape/callout, chart ringkasan, SmartArt, footnote, & komentar dokumen.
- Menghubungkan `TabKind::Word` ke `WordViewer` di [`core/arunika-ui/src/panels/center/mod.rs`](core/arunika-ui/src/panels/center/mod.rs).

### Batch 16 — Read-Only Presentation Deck Viewer (`DeckViewer`)
- Menambahkan dependensi crate internal [`core/arunika-deck`](core/arunika-deck/Cargo.toml) ke [`core/arunika-ui/Cargo.toml`](core/arunika-ui/Cargo.toml).
- Membangun [`core/arunika-ui/src/viewers/deck.rs`](core/arunika-ui/src/viewers/deck.rs) (penampil **strictly read-only** tanpa ribbon/editor): parser `.pptx` (`import_pptx_bytes`), panel thumbnail filmstrip kiri, navigasi slide `Prev`/`Next`, stage slide 16:9 flat untuk `TextBox`, `Shape`, `Table`, `Chart`, `SmartArt`, `Image`/`Media`, dan tampilan Speaker Notes.
- Menghubungkan `TabKind::Deck` ke `DeckViewer` di [`core/arunika-ui/src/panels/center/mod.rs`](core/arunika-ui/src/panels/center/mod.rs).

### Batch 17 — Read-Only PDF Viewer (`PdfViewer`)
- Menambahkan dependensi crate internal [`core/arunika-pdf`](core/arunika-pdf/Cargo.toml) ke [`core/arunika-ui/Cargo.toml`](core/arunika-ui/Cargo.toml).
- Membangun [`core/arunika-ui/src/viewers/pdf.rs`](core/arunika-ui/src/viewers/pdf.rs) (penampil **strictly read-only** tanpa ribbon/editor): parser `%PDF-` (`import_pdf_bytes`), panel bookmark & page navigator rail kiri, kontrol `Prev`/`Next` & Zoom `70%–150%`, serta kertas halaman flat untuk `Heading`, `Text`, `Table`, `Chart`, `Shape`, header/footer, watermark, & anotasi read-only.
- Menghubungkan `TabKind::Pdf` ke `PdfViewer` dan membersihkan fallback placeholder di [`core/arunika-ui/src/panels/center/mod.rs`](core/arunika-ui/src/panels/center/mod.rs).

### Batch 18 — Cutover, Optimasi Build, & Audit Penuh
- **Cutover Workspace:** Menghapus seluruh kode legacy `apps/` (React/Vite) dan `src-tauri/` (Tauri v2), memindahkan aset ikon notifikasi desktop ke [`core/arunika-engine/assets/128x128.png`](core/arunika-engine/assets/128x128.png), serta menetapkan `default-members = ["core/arunika-ui"]` di [`Cargo.toml`](Cargo.toml).
- **Optimasi Build & CI:** Mengaktifkan `incremental = true` pada `[profile.dev]` dengan `debug = "line-tables-only"`, `codegen-units = 16`, linker `rust-lld.exe` (`.cargo/config.toml`), menghapus graf dependensi Tauri/WebView2 lama dari workspace, memperbarui [`package.json`](package.json), [`scripts/gate-plan.mjs`](scripts/gate-plan.mjs), [`scripts/fast-gate.mjs`](scripts/fast-gate.mjs), dan [`.github/workflows/ci.yml`](.github/workflows/ci.yml) agar CI Linux memasang dependensi GPUI dan hanya menjalankan gate Rust.

---

## 4. Status Verifikasi

| Pemeriksaan | Hasil | Catatan |
| --- | --- | --- |
| `node -c scripts/gate-plan.mjs` | Lulus | Sintaks valid. |
| Audit Strict Flat & zero-komentar (`core/arunika-ui/src/**`, `core/arunika-engine/src/api.rs`) | **Lulus** | Nol komentar, nol `shadow*`, nol `linear_gradient`, nol literal hex/rgb. |
| `cargo test --workspace` | **Lulus (315/315)** | Semua 13 crate workspace (`contracts` 6, `deck` 6, `doc-routes` 2, `docs` 7, `engine` 83 + `runtime_integration` 6, `grid` 10 + `oracle_gridcraft` 18, `krilla` 21, `llm-runtime` 47, `pdf` 1, `tool-runtime` 64, `ui` 25, `webview` 1, `word` 2 + `oracle_wordcraft` 16) lulus penuh. |
| `cargo check -p arunika-ui --bins` | **Lulus** | Kompilasi binary utama `arunika-ui` 0 error & 0 warning. |
| `node scripts/fast-gate.mjs --changed --dry-run` | **Lulus** | Rencana diff-aware gate berjalan valid tanpa `apps/` / `src-tauri/`. |

---

## 5. Status Akhir

Migrasi penuh **Batch 1–18** ke **Pure-Rust GPUI (`core/arunika-ui`)** selesai. Aplikasi desktop utama berjalan 100% native GPUI + in-process `arunika-engine` dengan seluruh panel, halaman (`Settings`, `Knowledge`, `History`, `Tasks`), dan read-only document viewers (`Grid`, `Word`, `Deck`, `Pdf`).
