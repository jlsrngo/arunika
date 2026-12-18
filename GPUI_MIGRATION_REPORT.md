# Laporan Progres & Rencana Migrasi UI ke Pure-Rust GPUI

**Tanggal:** 2026-12-18  
**Branch:** `feature/gpui-ui` (worktree `E:\ARUNAKI-gpui`, bercabang dari `98245823`)  
**Status Saat Ini:** Batch 1 selesai; Batch 2 (Scaffold `core/arunika-ui`) selesai ditulis, namun build/test Rust dihentikan sebelum selesai atas permintaan user.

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
| **Batch 2** | Scaffold crate UI, tema flat, & aturan diff-aware gate | `apps/src/index.css` | `core/arunika-ui/{Cargo.toml,src/main.rs,themes/arunika.json}`, `Cargo.toml`, `scripts/gate-plan.mjs` | **Ditulis (test dihentikan)** (`49a90805`) |
| **Batch 3** | API in-process `arunika-engine` (session, chat, files, settings, event bus) | HTTP client ke `:4096` | `core/arunika-engine/src/*` | Belum |
| **Batch 4** | Shell layout utama (`TitleBar`, `DockArea`, `ActivityBar`, `StatusBar`) | `UnifiedWorkstationPage.tsx`, `WorkstationActivityBar.tsx`, `CenterStatusBar.tsx` | `core/arunika-ui/src/shell/*` | Belum |
| **Batch 5** | Panel kiri: File Explorer & Recent Canvases + Connect Folder | `WorkstationLeftExplorer.tsx`, `ExplorerRecentCanvases.tsx`, `ConnectFolderModal.tsx` | `core/arunika-ui/src/panels/explorer/*` | Belum |
| **Batch 6** | Panel kiri: Workspace Search & Quick Open | `WorkspaceSearchPanel.tsx`, `SearchSectionModal.tsx`, `QuickOpenFileModal.tsx` | `core/arunika-ui/src/panels/search/*` | Belum |
| **Batch 7** | Panel kiri: Source Control | `SourceControlPanel.tsx`, `ExplorerSourceControl.tsx` | `core/arunika-ui/src/panels/source_control/*` | Belum |
| **Batch 8** | Panel kiri & view: SOP Playbook + Folder Ingestion | `SopPlaybookPanel.tsx`, `SopPlaybookCenterView.tsx`, `FolderIngestionBanner.tsx` | `core/arunika-ui/src/panels/sop/*` | Belum |
| **Batch 9** | Panel kanan: Chat Panel, input, mentions/slash commands, question card | `WorkstationRightChat.tsx`, `chat/*`, `QuestionPromptCard.tsx` | `core/arunika-ui/src/panels/chat/*` | Belum |
| **Batch 10** | Panel tengah: Tab bar, breadcrumbs, editor teks, & split diff viewer | `WorkstationCenterPanel.tsx`, `tabs/*` | `core/arunika-ui/src/panels/center/*` | Belum |
| **Batch 11** | Halaman Settings | `SettingsPage.tsx` | `core/arunika-ui/src/pages/settings.rs` | Belum |
| **Batch 12** | Halaman Knowledge | `KnowledgePage.tsx` | `core/arunika-ui/src/pages/knowledge.rs` | Belum |
| **Batch 13** | Halaman History & Tasks Board | `HistoryPage.tsx`, `TasksBoardPage.tsx` | `core/arunika-ui/src/pages/{history,tasks}.rs` | Belum |
| **Batch 14** | Viewer: Spreadsheet / Grid | `SpreadsheetViewer.tsx`, `grid/GridRenderer.tsx` | `core/arunika-ui/src/viewers/grid.rs` | Belum |
| **Batch 15** | Viewer: Word Document | `WordViewer.tsx` | `core/arunika-ui/src/viewers/word.rs` | Belum |
| **Batch 16** | Viewer: Presentation Deck | `DeckViewer.tsx` | `core/arunika-ui/src/viewers/deck.rs` | Belum |
| **Batch 17** | Viewer: PDF | `PdfViewer.tsx` | `core/arunika-ui/src/viewers/pdf.rs` | Belum |
| **Batch 18** | Cutover: jadikan `arunika-ui` binary utama & hapus `apps/` + `src-tauri/` | `apps/**`, `src-tauri/**` | `Cargo.toml`, `scripts/gate-plan.mjs` | Belum |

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

---

## 4. Status Verifikasi

| Pemeriksaan | Hasil | Catatan |
| --- | --- | --- |
| `node -c scripts/gate-plan.mjs` | Lulus | Sintaks valid. |
| `node scripts/fast-gate.mjs --changed --dry-run` | Lulus | Mapping `core/arunika-ui/` → `arunika-ui` terbaca benar. |
| Cek komentar kode di `core/arunika-ui/src/**` | Lulus | Nol komentar (`//`, `/* */`). |
| `cargo test -p arunika-ui -j 2` | **Belum selesai (dihentikan)** | Dihentikan atas permintaan user setelah ~60 menit. Penyebab lambat: kompilasi pertama seluruh dependency (`windows`, `gpui`, `gpui-component`) dengan `opt-level = 2` di `Cargo.toml` serta build workspace lain yang sempat berjalan bersamaan di mesin yang sama. |

---

## 5. Langkah Lanjut Terdekat

1. Merge/rebase profil build terbaru dari `origin/main` (`19495cca`) ke `feature/gpui-ui` agar kompilasi dependency lebih ringan, lalu selesaikan `cargo test -p arunika-ui` hingga hijau.
2. Lanjut ke **Batch 3 (Engine In-Process API)** sebelum mulai porting panel satu per satu sesuai tabel batch di atas.
