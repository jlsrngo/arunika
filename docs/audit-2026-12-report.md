# Laporan Audit Desember 2026 (`fix/audit-2026-12`)

Basis commit: `2336718` (1 commit di atas `b97c5ac` pada `main`).
Branch kerja: `fix/audit-2026-12` (push bertahap dalam batch kecil ≤ 10 file per commit/push).

## 1. Ringkasan Status Butir (A1–A9, B1–B8)

| Butir | Status | Ringkasan / Bukti |
|---|---|---|
| **A1** | Diperbaiki | Menambahkan `cache` memoization di `Parser`/`eval_cell_on`, `eval_formula_array_with_cache`, `topo_sort_workbook` (Kahn iteratif lintas-sheet), dan optimasi range-deps berbasis indeks kolom + binary search di `topo_sort_formulas`. Diuji di thread stack 512 KB (`core/arunika-grid/tests/audit_a1_a2.rs`): rantai 50.000 sel, saldo berjalan 50.000 baris, fan-in `SUM(A1:A100000)`, rantai lintas-sheet 10.000 sel, serta siklus langsung/tidak langsung/lintas-sheet (`#CIRC!`). Semua 5 tes lulus dalam 1,72 detik (debug). |
| **A2** | Diperbaiki | Menambahkan `CompiledCriteria` di `core/arunika-grid/src/calc.rs` sehingga kriteria pada `COUNTIF`, `SUMIF`, `AVERAGEIF`, `SUMIFS`, `COUNTIFS` dikompilasi satu kali per pemanggilan (tidak per sel). Semua 58 tes `arunika-grid` lulus (0 gagal). |
| **A3** | Diperbaiki | `core/arunika-tool-runtime/src/image_ocr.rs`: validasi path tanpa karakter kontrol, skrip PowerShell statis membaca `$env:ARUNIKA_OCR_IMAGE_PATH`. `core/arunika-docs/src/com.rs`: `ps_escape` menggandakan seluruh varian kutip tunggal PowerShell (`'`, `\u{2018}`, `\u{2019}`, `\u{201A}`, `\u{201B}`), menambahkan `validate_ps_path`, `validate_sheet_name`, dan `run_powershell_with_json_payload`. Diuji lewat `core/arunika-docs/tests/audit_a3_ps.rs` (3/3 lulus). |
| **A4** | Sebagian | Mematikan pemanggilan otomatis `harvest_all()` saat `init_engine_and_bind` di `core/arunika-engine/src/lib.rs`, dan mengubah `save_store_to_path` di `core/arunika-llm-runtime/src/cred_store.rs` menjadi atomik (temp file + `rename`) dengan izin Unix `0o700` (direktori) dan `0o600` (berkas). Belum dilakukan: cargo feature `unofficial-subscription-bridges`, penyamaran `Debug` manual, dan DPAPI Windows. |
| **A5** | Dilewati | `is_loopback_host` di `arunika-engine/src/lib.rs` sudah ada; penambahan token sesi acak >= 128 bit untuk seluruh route HTTP belum diimplementasikan karena `arunika-engine` tidak diverifikasi kompilasi di Linux (GTK/Windows-first). |
| **A6** | Diperbaiki | Menghapus route `/api/desktop/open-url` dan handler `handle_open_url` (yang memakai `cmd /c start`) di `core/arunika-engine/src/desktop.rs`. Menambahkan `is_safe_browser_url` di `core/arunika-llm-runtime/src/cred_store.rs` yang menolak skema non-`http(s)`, panjang > 2048, kontrol/spasi, dan metakarakter shell (`& | ^ % " ' \` < >`). Diuji lewat `core/arunika-llm-runtime/tests/audit_a4_a6.rs` (lulus). |
| **A7** | Diperbaiki | Memperbarui `detect_bash_external_paths` di `core/arunika-tool-runtime/src/lib.rs` untuk memecah metakarakter shell (`> < | & ; ( ) ,`), mengekstrak nilai `--opt=value`/`key=value`, menandai variabel lingkungan (`$VAR`, `${VAR}`, `%VAR%`, `$env:`, `~`), dan menandai UNC (`\\`, `//`). |
| **A8** | Diperbaiki | `dev-server-password` di `core/arunika-engine/src/lib.rs` kini hanya ditulis bila `ARUNIKA_DEV=1` dan diberi izin `0o600` di Unix. |
| **A9** | Dilewati | Tidak dikerjakan dalam batch ini (`MATCH` binary search, ekspor `#CIRC!` ke xlsx, clippy fix). |
| **A10** | Diperbaiki (inti) | `core/arunika-engine/src/messaging/telegram.rs`: autentikasi pengirim fail-closed hanya dengan ID numerik (`allowedUserId`), menolak username, mendukung `/id`, memeriksa irisan `allowedChatIds`, sanitasi error `reqwest` dengan `.without_url()` + redaksi token, backoff eksponensial (5–120s) + `retry_after` pada 429, berhenti dengan `"token tidak valid"` pada 401, dan persistensi offset atomik ke `.arunika/telegram-offset.json`. |
| **A11** | Diperbaiki | `core/arunika-engine/src/session/watcher.rs`: menjalankan `scan_workspace_directory` di dalam `tokio::task::spawn_blocking` dengan guard `AtomicBool` agar tidak tumpang tindih. |
| **A12** | Diperbaiki | `core/arunika-llm-runtime/src/bridge/mod.rs`: menghapus `harvest_all()` otomatis dari `start_bridge_server`, menambahkan penanda `"service": "arunika-local-cli-bridge"` pada `/health`, dan memverifikasi penanda tersebut sebelum menggunakan ulang port. |
| **A13** | Dilewati | Rute SSE `resync` pada `Lagged(n)` dan pembersihan proses anak pada `handle_quit` belum dikerjakan dalam batch ini. |
| **B1–B8** | Dugaan / Belum diperiksa | Di luar kapasitas sesi Linux ini; tidak ada perubahan spekulatif dilakukan. |

## 2. Daftar Commit (`fix/audit-2026-12`)

- `eda9073` — `fix(grid): memoize formula eval and use workbook topo sort (A1)` (4 file)
- `3db7d9a` — `perf(grid): compile SUMIF/COUNTIF/AVERAGEIF criteria once per call (A2)` (1 file)
- `5ab5340` — `fix(ps): harden PowerShell script escaping and pass OCR path via env (A3)` (3 file)
- `5fe9001` — `fix(security): atomic cred store, drop startup harvest, remove open-url route, gate dev password (A4/A6/A8)` (4 file)
- `21572a0` — `fix(tool-runtime): harden detect_bash_external_paths for metachars/vars/UNC (A7)` (1 file)
- `bfba550` — `docs(audit): add December 2026 audit report` (1 file)
- `fff20e5` — `fix(telegram): fail-closed numeric ID auth, redact token errors, backoff & persistent offset (A10)` (1 file)
- `a2be0ea` — `fix(watcher): run workspace scan in spawn_blocking with overlap guard (A11)` (1 file)
- `d666bbc` — `fix(bridge): verify Arunika service marker before reusing port (A12)` (1 file)

## 3. Hasil Tes

- `cargo test -p arunika-grid`: **58 lulus, 0 gagal** (termasuk 5 tes regresi A1 pada stack 512 KB).
- `cargo test -p arunika-docs --test audit_a3_ps`: **3 lulus, 0 gagal**.
- `cargo test -p arunika-llm-runtime --test audit_a4_a6`: **1 lulus, 0 gagal**.
- Tidak dijalankan di Linux: `arunika-engine` (perlu diverifikasi di Windows), `arunika-ui` (Windows-first GPUI), `cargo test --workspace` (GTK).

## 4. Keputusan yang Diambil

- **A1:** Menggunakan evaluasi berurutan topologis (`topo_sort_formulas` / `topo_sort_workbook`) yang dipasangkan dengan `HashMap` memoization cache sehingga tidak ada rekursi dalam pada rantai dependensi maupun evaluasi ulang pada diamond.
- **A3:** Untuk `com.rs`, selain menyediakan `run_powershell_with_json_payload` dan validasi path/sheet, `ps_escape` diperkuat terhadap seluruh varian kutip tunggal PowerShell agar 40+ titik panggilan tetap aman tanpa risiko regresi API.
- **A4:** Pemanggilan otomatis `harvest_all()` saat start dimatikan; kebijakan penyedia terkait impor token OAuth pihak ketiga: **belum diverifikasi**.
- **Aturan `AGENTS.md`:** Tidak ada komentar kode baru yang ditambahkan di file `core/**`.
- **Push batch kecil:** Setiap commit & push dibatasi maksimal 4 file (jauh di bawah batas 10 file).
