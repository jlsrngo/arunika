# Referensi opencode untuk Arunika

Dokumen ini mencatat tag opencode yang dijadikan acuan perilaku untuk perbaikan Arunika (lihat `ARUNAKI_ALIGN_OPENCODE_PROMPT.md`).

## Status Tugas 1: Mencari Tag Acuan ✓ COMPLETED

### Tag Acuan yang Dipilih: **v1.18.35**

- **Tag:** `v1.18.35`
- **Commit:** `53d1eabb61e21162157817bf677da0a4ad3332e3`
- **Repo:** https://github.com/anomalyco/opencode
- **Permalink:** https://github.com/anomalyco/opencode/tree/v1.18.35

### Cara Menemukan Tag

1. Ekstrak 57 file prompt dari AR commit `fb03298` (18 session, 39 tool)
2. Cek v1.19.6: tidak punya `copilot-gpt-5.txt`, `plan-enter.txt` → terlalu baru
3. GitHub API fetch v1.18.35: punya `copilot-gpt-5.txt`, `plan-reminder-anthropic.txt`, `plan-enter.txt` → MATCH

### Temuan Awal

**Commit Arunika yang di-pin:**
- Commit: `fb032980be1d5bb380e25d7b465ea07fe44ea0a1`
- Repo: https://github.com/jlsrngo/arunika

**File prompt di AR commit `fb03298` (57 file):**
- Session prompts (18): `anthropic.txt`, `beast.txt`, `build-switch.txt`, `codex.txt`, `compaction.txt`, `copilot-gpt-5.txt`, `default.txt`, `explore.txt`, `gemini.txt`, `gpt.txt`, `kimi.txt`, `meta.txt`, `plan.txt`, `plan-mode.txt`, `plan-reminder-anthropic.txt`, `summary.txt`, `title.txt`, `trinity.txt`
- Tool prompts (39): `apply_patch.txt`, `bash.txt`, `browse-website.txt`, `edit.txt`, `excel_com.txt`, `excel_read.txt`, `glob.txt`, `governance.txt`, `grep.txt`, `image_ocr.txt`, `lsp.txt`, `open_document_app.txt`, `pdf_read.txt`, `plan-enter.txt`, `plan-exit.txt`, `ppt_com.txt`, `ppt_read.txt`, `question.txt`, `read.txt`, `reconcile.txt`, `skill.txt`, `sop.txt`, `synthesize.txt`, `task.txt`, `telegram.txt`, `todowrite.txt`, `webfetch.txt`, `websearch.txt`, `word_com.txt`, `word_read.txt`, `write.txt`, `zen_adjust_stock.txt`, `zen_drawer.txt`, `zen_edit.txt`, `zen_order.txt`, `zen_receipt.txt`, `zen_search.txt`, `zen_shift.txt`, `zen_void.txt`

**File prompt di opencode v1.19.6 (27 file):**
- Session prompts (13): `anthropic.txt`, `beast.txt`, `build-switch.txt`, `codex.txt`, `default.txt`, `gemini.txt`, `gpt-astra.txt`, `gpt.txt`, `kimi.txt`, `meta.txt`, `plan-mode.txt`, `plan.txt`, `trinity.txt`
- Tool prompts (14): `apply_patch.txt`, `edit.txt`, `glob.txt`, `grep.txt`, `lsp.txt`, `plan-exit.txt`, `question.txt`, `read.txt`, `skill.txt`, `task.txt`, `todowrite.txt`, `webfetch.txt`, `websearch.txt`, `write.txt`, `shell/shell.txt`

**File yang AR punya tapi OC v1.19.6 tidak:**
- Session: `copilot-gpt-5.txt`, `compaction.txt`, `plan-reminder-anthropic.txt`, `summary.txt`, `title.txt`, `explore.txt`
- Tool: `bash.txt`, `browse-website.txt`, `plan-enter.txt`, dan semua tool khusus Arunika (excel_*, word_*, ppt_*, pdf_read, image_ocr, governance, reconcile, sop, synthesize, telegram, zen_*, open_document_app)

**File yang OC v1.19.6 punya tapi AR tidak:**
- Session: `gpt-astra.txt`
- Tool: `shell/shell.txt` (di subdirektori)

**Analisis:**
- AR berasal dari opencode v1 yang **lebih tua** dari v1.19.6 (punya `copilot-gpt-5.txt`, `plan-enter.txt` yang disebutkan dokumen sebagai file yang sudah tidak ada di v1.19.6)
- File `default.txt` AR vs OC v1.19.6: berbeda signifikan (9972 chars vs 8623 chars, SHA256 berbeda)
- Banyak tool prompt di AR adalah tambahan khusus Arunika (document COM, POS zen_*, SOP, reconcile, governance, telegram)

**Kesimpulan Sementara:**
Tag v1.19.6 BUKAN tag acuan karena:
1. Tidak memiliki file yang ada di AR (`copilot-gpt-5.txt`, `plan-enter.txt`)
2. Konten file yang overlap berbeda signifikan
3. AR kemungkinan berasal dari tag v1.0.x - v1.18.x (sebelum penghapusan file lama)

**Langkah Berikutnya:**
- Fetch dan periksa tag v1.18.x yang lebih tua untuk menemukan tag dengan file prompt yang cocok dengan AR
- Bandingkan konten file prompt yang overlap (hash SHA256) untuk menemukan tag dengan selisih terkecil
- Dokumentasikan tag acuan final, cara menemukannya, dan daftar selisih yang disengaja

---

## Keputusan Bagian 4 (dari ARUNAKI_ALIGN_OPENCODE_PROMPT.md)

Keputusan sudah dikonfirmasi oleh user:

1. **Tool bash (F2):** Dipertahankan dengan permission `ask`; path di luar workspace di-check pada argumen yang terdeteksi. Tool bash tidak dihapus.

2. **Agent & subagent (F3):** Pakai semua agent + subagent seperti opencode (registry agent build/plan/general/explore, tool task, prompt per agent).

3. **Doom-loop (F6):** Ikuti opencode: `ask` setelah 3 panggilan identik beruntun (bukan hard-block).

4. **History per step (F7):** Reload history tiap step seperti opencode (tiap iterasi step memuat ulang history dari store).

5. **Scope kerja:** Jalankan seluruh prompt (Tugas 1-5), urut, commit per perubahan perilaku.

---

## Verifikasi Temuan (F1-F8) di Kode Saat Ini

Verifikasi dilakukan terhadap repo lokal `F:\JS\Arunika` (HEAD: `c2ff3c62`).

### F1. Permission tidak pernah dipanggil di jalur eksekusi ✓ VERIFIED
- **Lokasi:** `core/arunika-engine/src/permission/mod.rs:111` (`ask_permission` didefinisikan)
- **Jalur tool:** `core/arunika-tool-runtime/src/lib.rs:175` (`execute_tool_call`)
- **Status:** `execute_tool_call` tidak memanggil `ask_permission`; hanya langsung eksekusi tool
- **Catatan:** Default ruleset `"allow"` di `APPROVED_RULES` (static global, bukan per session)

### F2. `bash` tidak dibatasi isi perintahnya ✓ VERIFIED
- **Lokasi:** `core/arunika-tool-runtime/src/bash.rs:33` (`execute_bash`)
- **Status:** Hanya `cwd` yang dicek lewat `resolve_isolated_path`; perintah bebas menyentuh path di luar workspace
- **Shell:** Windows: `cmd.exe /C`, Unix: `/bin/sh -c`

### F3. Tidak ada agent maupun subagent ✓ VERIFIED
- **Lokasi:** `core/arunika-llm-runtime/src/session/agent_turn.rs:27` dan `:820`
- **Status:** `"agent": "default"` hardcoded; hanya `prompt/default.txt` dimuat (`:32`)
- **File prompt tersedia tapi tidak dipakai:** `plan.txt`, `explore.txt`, `task.txt`, `anthropic.txt`, `gpt.txt`, `gemini.txt`, `kimi.txt`, `beast.txt`, `codex.txt`, dll.
- **Tool `task` tidak ada:** Tidak terdaftar di `core/arunika-tool-runtime/src/lib.rs` (`execute_tool_call`)

### F4. Bug `wildcard_match` ✓ VERIFIED
- **Lokasi:** `core/arunika-engine/src/permission/mod.rs:81-95`
- **Bug:** Baris `:94`: `target.contains(parts[0])` → untuk pola dengan ≥2 bintang, `parts[0]` bisa `""`, sehingga SELALU cocok
- **Contoh:** `*.env*` vs `readme.md` → `true` (salah); `*secret*key*` vs `hello.txt` → `true` (salah)
- **opencode:** Kompilasi pola ke regex (`OC/util/wildcard.ts#L3-L18`)

### F5. `truncator` panic pada teks non-ASCII ✓ VERIFIED
- **Lokasi:** `core/arunika-tool-runtime/src/truncator.rs:30`
- **Bug:** `format!("{}... [line truncated]", &line[..MAX_LINE_LENGTH])` → memotong per byte (bukan char boundary)
- **Risiko:** Karakter multibyte (Indonesia/Unicode) di byte ke-2000 → panic "not a char boundary"
- **Batas:** 2000 baris, 50 KB (sama dengan opencode)

### F6. Doom-loop berbeda perilaku ✓ VERIFIED
- **Lokasi:** `core/arunika-llm-runtime/src/session/doom_loop.rs`
- **Perilaku Arunika:** Hard-block pada 3 panggilan identik beruntun ATAU panggilan identik ke-4 di satu turn meski tidak beruntun (`:49`)
- **Perilaku opencode:** 3 tool call identik beruntun → `permission.ask({permission:"doom_loop"})`, user memutuskan (`OC/session/processor.ts#L356-L373`)
- **Test:** `doom_loop.rs:81-106` (blokir langsung, tidak ada `ask`)

### F7. Loop tool ada di memori ✓ VERIFIED
- **Lokasi:** `core/arunika-llm-runtime/src/session/agent_turn.rs:101` (`chat_messages` dibangun sekali)
- **Loop:** `for _step in 0..25` (`:382`); history tidak di-reload tiap step
- **opencode:** Tiap iterasi `while (true)` memuat ulang pesan dari DB (`OC/session/prompt.ts#L1088-L1095`)

### F8. Semua tool dikirim di setiap request ✓ VERIFIED
- **Lokasi:** `core/arunika-tool-runtime/src/lib.rs:119` (`should_attach_document_tools` selalu `true`)
- **Status:** Semua tool (termasuk `zen_*` POS) dikirim ke LLM tanpa filter
- **opencode:** Filter tool lewat permission agent dan registry (`OC/tool/registry.ts`)
- **Bug kecil:** `lib.rs:192` alias `apply_patch` -> `edit` (skema berbeda, tool `apply_patch` tidak diekspos)

---

## Perbedaan yang Disengaja (vs opencode `v1.18.35`)

1. **Domain Tools Khusus Arunika:** Arunika mempertahankan tool dokumen kantor (`excel_read`, `word_read`, `ppt_read`, `pdf_read`, `excel_com`, `word_com`, `ppt_com`, `image_ocr`, `open_document_app`) serta modul operasional (`sop`, `reconcile`, `synthesize`, `governance`, `telegram`, `tasks`).
2. **POS `zen_*` Tools:** Dipertahankan tetapi hanya dikirim ke LLM ketika modul POS terdeteksi aktif (`zen::is_zen_active()`).
3. **Shell `bash` (Windows-first):** Dipertahankan dengan permission `ask` dan deteksi path eksternal (`external_directory`), menggunakan `cmd.exe /C` di Windows dan `/bin/sh -c` di Unix.
4. **Arsitektur Multi-Crate Rust:** Perilaku diimplementasikan across `arunika-contracts` (`ToolHost`, `LlmHostContext`), `arunika-tool-runtime`, `arunika-llm-runtime`, dan `arunika-engine`.
5. **Tool `apply_patch`:** Diimplementasikan penuh (`apply_patch.rs`) dengan format `*** Begin Patch` / `*** Add File:` / `*** Update File:` / `*** Delete File:` / `*** Move to:` dan permission `edit`; alias keliru `apply_patch -> edit` dihapus.
6. **Tool `webfetch` & `skill`:** Diimplementasikan (`webfetch.rs`, `skill.rs`) dengan permission `webfetch` dan `skill`.
7. **Tool `read`, `glob`, `grep`, `bash`, `write`:** Diselaraskan dengan opencode `v1.18.35` (`read` 1-indexed + `<line>: <content>` + batas 2000 char/baris & 50KB + deteksi biner + saran file mirip; `glob` parameter `path` & batas 100; `grep` regex & brace `include`; `bash` parameter `timeout` & `description`; `write` `capture_baseline_before_write`).
8. **Tool `plan_enter` & `plan_exit`:** Diimplementasikan (`plan.rs`), difilter per agent (`plan_enter` hanya di `build`, `plan_exit` hanya di `plan`), dan memperbarui agent aktif di tengah turn.
9. **SSE Streaming LLM:** `agent_turn.rs` menggunakan `"stream": true` dan memancarkan `session.next.text.delta` / `session.next.reasoning.delta` secara real-time dengan fallback JSON non-streaming.
10. **Tool `lsp` & `<available_skills>`:** `lsp` tool (`lsp.rs`) diimplementasikan dengan klien JSON-RPC stdio (`rust-analyzer`, `typescript-language-server`, `pyright-langserver`, `gopls`); skill workspace/user otomatis diinjeksikan sebagai blok `<available_skills>` ke system prompt.
11. **Session & Permission UI Parity:** Rute `session/:id/todo`, `diff`, `children`, `fork`, `revert`, `unrevert` diimplementasikan penuh di `arunika-engine`, dan event `permission.asked` ditangani oleh UI (`apps/src/lib/engine.ts`, `useWorkstationChat.ts`).
12. **MCP Client Eksternal:** Diimplementasikan (`core/arunika-tool-runtime/src/mcp.rs`): stdio lokal + remote StreamableHTTP/SSE, discovery/eksekusi tool, ekstraksi `instructions` sebagai `<mcp_instructions>`, dan endpoint `/api/mcp`. OAuth/resources/prompts/catalog belum (lihat `docs/opencode-v1.19.6-gap-report.md`).

---

## Status Akhir Temuan (F1–F8)

| ID | Status | Commit | Verifikasi |
|---|---|---|---|
| **F1** | **DIPERBAIKI** | `dc63ded7`, `e833dd07` | Ruleset per-session (`SESSION_APPROVED_RULES`), `default_ruleset()`, evaluasi last-match-wins (`evaluate_rulesets`), terpasang di `ToolHost` & `LlmHostContext`. `cargo test -p arunika-engine --lib` (38 passed), `arunika-tool-runtime --lib` (33 passed), `runtime_integration` (2 passed). |
| **F2** | **DIPERBAIKI** | `e833dd07` | `execute_tool_call` meminta permission `bash` dan memeriksa path argumen/workdir terhadap workspace (`external_directory`). `cargo test -p arunika-tool-runtime --lib` (33 passed). |
| **F3** | **DIPERBAIKI** | `186b4e65`, `cb09a544` | Registry agent `build`/`plan`/`general`/`explore` (`session/agent.rs`), prompt per model & pengingat mode plan, event step memakai nama agent sebenarnya, serta tool `task` subagent dengan batas kedalaman & propagasi batal. `cargo test -p arunika-llm-runtime --lib` (19 passed). |
| **F4** | **DIPERBAIKI** | `914aa26c`, `dc63ded7` | `wildcard_match` berbasis regex (`*` -> `.*`, `?` -> `.`, trailing ` *` opsional, normalisasi `\` -> `/`, case-insensitive di Windows). `cargo test -p arunika-engine --lib` (38 passed). |
| **F5** | **DIPERBAIKI** | `914aa26c` | `truncator.rs` memotong baris panjang pada batas karakter UTF-8 (`char_indices()`), aman untuk teks non-ASCII/multibyte. `cargo test -p arunika-tool-runtime --lib` (33 passed). |
| **F6** | **DIPERBAIKI** | `0628df0d` | `DoomLoopDetector` hanya memicu setelah 3 panggilan identik beruntun dan meminta permission `doom_loop` via `LlmHostContext::ask_permission` (bukan hard-block). `cargo test -p arunika-llm-runtime --lib` (19 passed). |
| **F7** | **DIPERBAIKI** | `5f297426` | Loop step me-reload history dari `SessionStoreData` setiap iterasi (`_step > 0`) dan memberi pesan jelas + event `session.next.step.limit` saat batas step tercapai. `cargo test -p arunika-llm-runtime --lib` (19 passed). |
| **F8** | **DIPERBAIKI** | `cb09a544` | Tool difilter per agent (`is_tool_allowed`), `zen_*` hanya aktif bila POS aktif, `should_attach_document_tools` & alias `apply_patch -> edit` dihapus. `cargo test --workspace` hijau. |

---

## Cara Menemukan Tag Acuan (Metode)

1. Ekstrak file prompt dari commit AR `fb03298` → 57 file
2. Ambil daftar tag opencode v1.x dari remote
3. Bandingkan daftar nama file: AR punya file yang tidak ada di v1.19.6 (`copilot-gpt-5.txt`, `plan-enter.txt`)
4. Fetch tag v1.18.x yang lebih tua untuk mencari tag dengan file yang cocok
5. Bandingkan konten file yang overlap (hash SHA256) untuk menemukan tag dengan selisih terkecil
6. Dokumentasikan tag acuan final dan selisih konten

---

_Dokumen ini dibuat: 2026-12-17_  
_Status: Tugas 1 selesai; status gap per fitur ada di `docs/opencode-v1.19.6-gap-report.md`_
