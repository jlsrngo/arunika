# Laporan Audit Desember 2026 (`fix/audit-2026-12`)

Basis commit: `2336718` (1 commit di atas `b97c5ac` pada `main`).
Branch kerja: `fix/audit-2026-12` (push bertahap dalam batch kecil ≤ 10 file per commit/push).

## 1. Ringkasan Status Butir (A1–A9, B1–B8)

| Butir | Status | Ringkasan / Bukti |
|---|---|---|
| **A1** | Diperbaiki | Menambahkan `cache` memoization di `Parser`/`eval_cell_on`, `eval_formula_array_with_cache`, `topo_sort_workbook` (Kahn iteratif lintas-sheet), dan optimasi range-deps berbasis indeks kolom + binary search di `topo_sort_formulas`. Diuji di thread stack 512 KB (`core/arunika-grid/tests/audit_a1_a2.rs`). **Catatan:** tes A1 lama mengisi `m.formulas.insert(...)` langsung sehingga belum mencakup jalur `set_cell` dan impor `.xlsx` (ditutup oleh A1b). |
| **A1b** | Diperbaiki | Menutup jalur rekursif/kuadratik di `GridModel::set_cell` dan impor `.xlsx` (`core/arunika-grid/src/{calc,model,engine,xlsx}.rs`): menambahkan mode bulk (`begin_bulk()`/`end_bulk()`/`set_formula_deferred()`), `DepGraph` transien + `recalculate_from(addr)` untuk `set_cell` interaktif (formula & non-formula), batas kedalaman rekursi `MAX_EVAL_DEPTH = 256` (`#REF!`), dan `UndoEntry::Cell` O(1) di `GridEngine`. Diuji lewat T1–T5 (`core/arunika-grid/tests/audit_a1b_a1c.rs`). Rantai `set_cell` 50.000 sel: **183,14 ms** (release, stack 512 KB); impor `.xlsx` 20.000 baris: **251,39 ms** (sebelum: stack overflow pada ≥4.000 / 10.000). |
| **A1c** | Diperbaiki | Mengubah `compress_sheet_for_llm` dan `verify_grid_model` (`core/arunika-grid/src/sheet_intel.rs`) agar mengiterasi hanya sel tersimpan (`CellStore::iter()` dan `formulas.keys()`), bukan `0..=row_count × 0..=col_count`. Menambahkan anggaran `MAX_COMPRESS_CELLS = 200_000` dengan penanda `"dipangkas"` (`truncated: true`) dan guard waktu 2 detik di `grid_ir` (`core/arunika-tool-runtime/src/grid.rs`, mengembalikan `compressed_map: null` + `compressed_map_note` bila terlampaui). Diuji lewat T6–T8. Pojok jauh `XFD1048576`: **0,014 ms** (sebelum: ~60 detik). |
| **A2** | Diperbaiki | Menambahkan `CompiledCriteria` di `core/arunika-grid/src/calc.rs` sehingga kriteria pada `COUNTIF`, `SUMIF`, `AVERAGEIF`, `SUMIFS`, `COUNTIFS` dikompilasi satu kali per pemanggilan (tidak per sel). Semua 73 tes `arunika-grid` lulus (0 gagal). |
| **A3** | Diperbaiki | `core/arunika-tool-runtime/src/image_ocr.rs`: validasi path tanpa karakter kontrol, skrip PowerShell statis membaca `$env:ARUNIKA_OCR_IMAGE_PATH`. `core/arunika-docs/src/com.rs`: `ps_escape` menggandakan seluruh varian kutip tunggal PowerShell (`'`, `\u{2018}`, `\u{2019}`, `\u{201A}`, `\u{201B}`), menambahkan `validate_ps_path`, `validate_sheet_name`, dan `run_powershell_with_json_payload`. Diuji lewat `core/arunika-docs/tests/audit_a3_ps.rs` (3/3 lulus). |
| **A4** | Sebagian | Mematikan pemanggilan otomatis `harvest_all()` saat `init_engine_and_bind` di `core/arunika-engine/src/lib.rs`, dan mengubah `save_store_to_path` di `core/arunika-llm-runtime/src/cred_store.rs` menjadi atomik (temp file + `rename`) dengan izin Unix `0o700` (direktori) dan `0o600` (berkas). Belum dilakukan: cargo feature `unofficial-subscription-bridges`, penyamaran `Debug` manual, dan DPAPI Windows. |
| **A5** | Dilewati | `is_loopback_host` di `arunika-engine/src/lib.rs` sudah ada; penambahan token sesi acak >= 128 bit untuk seluruh route HTTP belum diimplementasikan karena `arunika-engine` tidak diverifikasi kompilasi di Linux (GTK/Windows-first). |
| **A6** | Diperbaiki | Menghapus route `/api/desktop/open-url` dan handler `handle_open_url` (yang memakai `cmd /c start`) di `core/arunika-engine/src/desktop.rs`. Menambahkan `is_safe_browser_url` di `core/arunika-llm-runtime/src/cred_store.rs` yang menolak skema non-`http(s)`, panjang > 2048, kontrol/spasi, dan metakarakter shell (`& | ^ % " ' \` < >`). Diuji lewat `core/arunika-llm-runtime/tests/audit_a4_a6.rs` (lulus). |
| **A7** | Diperbaiki | Memperbarui `detect_bash_external_paths` di `core/arunika-tool-runtime/src/lib.rs` untuk memecah metakarakter shell (`> < | & ; ( ) ,`), mengekstrak nilai `--opt=value`/`key=value`, menandai variabel lingkungan (`$VAR`, `${VAR}`, `%VAR%`, `$env:`, `~`), dan menandai UNC (`\\`, `//`). |
| **A8** | Diperbaiki | `dev-server-password` di `core/arunika-engine/src/lib.rs` kini hanya ditulis bila `ARUNIKA_DEV=1` dan diberi izin `0o600` di Unix. |
| **A9** | Sebagian (MATCH selesai) | `MATCH(..., 1/-1)` sudah menggunakan pencarian biner pada data terurut dan mengembalikan `#N/A` untuk rentang kosong (diverifikasi oleh `a9_match_binary_search_sorted_ranges` dan `excel_edge_match_empty_and_single_element`). |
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

- `cargo test -p arunika-grid`: **73 lulus, 0 gagal, 1 ignored** (`probe_a1b_a1c_timings`), termasuk tes regresi A1 pada stack 512 KB dan T1–T7 (A1b/A1c).
- `cargo test -p arunika-tool-runtime`: **83 lulus, 0 gagal** (termasuk T8 `grid_ir`).
- `cargo test -p arunika-docs --test audit_a3_ps`: **3 lulus, 0 gagal** (total crate `arunika-docs`: 12 lulus).
- `cargo test -p arunika-llm-runtime --test audit_a4_a6`: **1 lulus, 0 gagal**.
- `cargo clippy -p arunika-grid --all-targets`: **0 error** (23 warning gaya lama di luar kode baru).
- Tidak dijalankan di Linux: `arunika-engine` (perlu diverifikasi di Windows), `arunika-ui` (Windows-first GPUI), `cargo test --workspace` (GTK).

## 4. Keputusan yang Diambil

- **A1:** Menggunakan evaluasi berurutan topologis (`topo_sort_formulas` / `topo_sort_workbook`) yang dipasangkan dengan `HashMap` memoization cache sehingga tidak ada rekursi dalam pada rantai dependensi maupun evaluasi ulang pada diamond.
- **A1b:** `GridEngine::push_undo` diubah dari kloning penuh `GridModel` ke delta `UndoEntry::Cell` (dan `UndoEntry::Full(Box<GridModel>)` untuk operasi struktural) agar `set_cell` interaktif benar-benar O(1) secara alokasi; impor `.xlsx` menggunakan `begin_bulk()`/`set_formula_deferred()`/`end_bulk()` sekali dengan pemulihan nilai cache `<v>` untuk sel kosong atau error non-`#CIRC!`.
- **A1c:** Batas kerja `MAX_COMPRESS_CELLS = 200_000` dipakai di `compress_sheet_for_llm` agar sheet sangat besar tetap cepat dan ditandai `truncated: true` (`"dipangkas"`). Di `grid_ir`, kompresor dibatasi guard waktu 2 detik agar tidak pernah menggagalkan aksi utama.
- **A3:** Untuk `com.rs`, selain menyediakan `run_powershell_with_json_payload` dan validasi path/sheet, `ps_escape` diperkuat terhadap seluruh varian kutip tunggal PowerShell agar 40+ titik panggilan tetap aman tanpa risiko regresi API.
- **A4:** Pemanggilan otomatis `harvest_all()` saat start dimatikan; kebijakan penyedia terkait impor token OAuth pihak ketiga: **belum diverifikasi**.
- **Aturan `AGENTS.md`:** Tidak ada komentar kode baru yang ditambahkan di file `core/**`.
- **Push batch kecil:** Setiap commit & push dibatasi maksimal 6 file (di bawah batas 10 file).

## 5. Hasil Probe Release (`probe_a1b_a1c_timings`)

| Probe | Sebelum | Sesudah (release) | Target |
|---|---:|---:|---|
| `set_cell` rantai 500 sel | — | **2,075 ms** | tidak crash |
| `set_cell` rantai 2.000 sel | ~2.000 ms | **6,909 ms** | tidak crash |
| `set_cell` rantai 4.000 sel | stack overflow | **12,280 ms** | tidak crash |
| `set_cell` rantai 20.000 sel | stack overflow | **71,414 ms** | tidak crash |
| `set_cell` rantai 50.000 sel | stack overflow | **183,144 ms** | < 3.000 ms |
| impor `.xlsx` saldo 3.000 baris | 7.800 ms | **48,548 ms** | tidak crash |
| impor `.xlsx` saldo 10.000 baris | stack overflow | **120,625 ms** | tidak crash |
| impor `.xlsx` saldo 20.000 baris | stack overflow | **251,387 ms** | < 3.000 ms |
| `compress_sheet_for_llm` pojok jauh `XFD1048576` | ~60.000 ms | **0,014 ms** | < 100 ms |
| `verify_grid_model` pojok jauh `XFD1048576` | — | **0,001 ms** | < 100 ms |

