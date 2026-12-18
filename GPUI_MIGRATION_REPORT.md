# Laporan Progres Migrasi UI ke Pure-Rust GPUI

**Tanggal:** 2026-12-18  
**Branch:** `feature/gpui-ui` (worktree `E:\ARUNAKI-gpui`, bercabang dari `98245823`)  
**Status Batch Saat Ini:** Batch 2 (Scaffold `core/arunika-ui`) selesai ditulis; test Rust dihentikan sebelum selesai atas permintaan user.

---

## 1. Ringkasan Pekerjaan yang Sudah Dikerjakan

### Batch 1 — Dokumentasi & Rencana Migrasi (`98245823`, sudah di `main` & `feature/gpui-ui`)
- Menetapkan arsitektur UI baru berbasis **GPUI + gpui-component** (`gpui-kit 1.0.0`) tanpa WebView/HTML/CSS/JS di `docs/DESIGN.md` dan `docs/ARCHITECTURE.md`.
- Menjadikan `core/arunika-ui` sebagai leaf crate yang memanggil `arunika-engine` secara in-process, membekukan `apps/` + `src-tauri/` (bug fix only) sampai cutover.
- Memperbarui panduan audit dan aturan agen di `docs/AUDIT-GUIDE.md`, `AGENTS.md`, dan `docs/README.md`.

### Batch 2 — Scaffold `core/arunika-ui` & Tema Flat (Batch Ini)
- **`Cargo.toml` & `Cargo.lock`:** Mendaftarkan `core/arunika-ui` ke workspace Cargo dengan `gpui-kit = "1"` (`default-features = false`, fitur `gpui-fast`, `component`, `assets`).
- **`core/arunika-ui/src/main.rs`:** Window minimal GPUI (`Workstation`) yang menginisialisasi `gpui_kit`, memuat tema Arunika, dan menyertakan unit test validasi tema (`arunika_theme_parses_flat_with_all_declared_colors_mapped`).
- **`core/arunika-ui/themes/arunika.json`:** Tema `Arunika Dark` & `Arunika Light` berbasis `ThemeSet` dengan aturan Strict Flat (`shadow: false`, `radius: 6`, `radius.lg: 8`, warna aksen `#cf6613` / hover `#b8580f` dari CSS saat ini).
- **`scripts/gate-plan.mjs` & `docs/AUDIT-GUIDE.md`:** Menambahkan mapping diff-aware `core/arunika-ui/` → `cargo test -p arunika-ui`.
- **Lingkungan Toolchain Lokal:** Update Rust stable `1.99.1` → `1.100.1` karena `gpui-kit 1.0.0` membutuhkan API Rust 1.100 (`DropGuard` dan `trim_prefix`).

---

## 2. Status Verifikasi

| Pemeriksaan | Hasil | Catatan |
| --- | --- | --- |
| `node -c scripts/gate-plan.mjs` | Lulus | Sintaks valid. |
| `node scripts/fast-gate.mjs --changed --dry-run` | Lulus | Mapping `core/arunika-ui/` → `arunika-ui` terbaca benar. |
| Cek komentar kode di `core/arunika-ui/src/**` | Lulus | Nol komentar (`//`, `/* */`). |
| `cargo test -p arunika-ui -j 2` | **Belum selesai (dihentikan)** | Dihentikan atas permintaan user setelah ~60 menit. Penyebab lambat: kompilasi pertama seluruh dependency (`windows`, `gpui`, `gpui-component`) dengan `opt-level = 2` di `Cargo.toml` serta build workspace lain yang sempat berjalan bersamaan di mesin yang sama. |

---

## 3. Rencana Batch Selanjutnya (1 Panel / 1 Bagian = 1 Batch)

1. **Tuntaskan Build & Test Batch 2:** Pertimbangkan merge/rebase profil build dari `origin/main` (`19495cca`) lalu selesaikan `cargo test -p arunika-ui` hingga hijau.
2. **Engine In-Process API:** Ekspos API session/chat/files/settings + `broadcast::Receiver` di `arunika-engine` untuk dipakai `arunika-ui` tanpa HTTP `:4096`.
3. **Migrasi Panel Bertahap (1 panel per batch):**
   - Shell layout (`TitleBar` + `DockArea` + `ActivityBar`)
   - Left Explorer
   - Workspace Search
   - Source Control
   - SOP Playbook
   - Right Chat Panel
   - Center Tabs + Editor
   - Halaman Settings, Knowledge, History, TasksBoard
   - Document Viewers (Grid, Word, Deck, PDF)
4. **Cutover:** Jadikan `arunika-ui` binary desktop utama dan hapus `apps/`, `src-tauri/`, serta tooling Node terkait.
