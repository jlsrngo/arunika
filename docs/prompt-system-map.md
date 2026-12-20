# Peta Sistem Prompt Arunika

Status: **Audit read-only (tidak mengubah logika produksi).** Dokumen ini menjelaskan bagaimana Arunika merakit system prompt, memilih template per model, menyuntikkan instruksi/memori/dokumen/skill, menjalankan kompaksi, dan membuka titik ekstensi plugin — tanpa menyalin tipe struct internal.

Referensi commit yang diverifikasi:
- **Arunika (`jlsrngo/arunika`, branch `main`):** `3eca37f4`
- **opencode HEAD (`anomalyco/opencode`):** `525d80a1876e5167387251177579432dd1ccbae3` (clone lokal: `scratch/opencode-head`)
- **opencode `v1.19.6`:** `f4e363c8295fa90a03dddc451882fffe8fbce357` (worktree lokal: `scratch/opencode-v1.19.6`)

> Catatan nomor baris: `core/arunika-llm-runtime/src/session/agent_turn/context.rs` baris `1–473` identik dengan `3eca37f4`; hanya ditambahkan satu tes `#[ignore]` audit (`dump_prompt_audit_matrix`) di dalam `#[cfg(test)] mod tests`.

> [!IMPORTANT]
> **Update setelah audit (penyatuan prompt):** usulan P0/P1 sudah diterapkan. Semua model kini memakai `session/prompt/base.txt` (eks `default.txt`, referensi usang diperbaiki) + overlay pendek opsional di `session/prompt/overlay/{anthropic,gpt,gemini,kimi}.txt` lewat `model_prompt_overlay`/`select_model_prompt` di `session/agent.rs`. Agent `plan` tidak lagi mengganti base prompt. `Current local time` dan reminder plan/build dipindah dari system prompt ke `<system-reminder>` di akhir pesan user giliran ini (`agent_turn/context.rs`). File salinan opencode (`anthropic`, `beast`, `codex`, `copilot-gpt-5`, `gemini`, `gpt`, `kimi`, `meta`, `trinity`, `plan-mode`, `plan-reminder-anthropic`) dihapus. Bagian di bawah menggambarkan kondisi audit pada `3eca37f4`.

---

## 1. Alur End-to-End (Pesan Pengguna → Request LLM)

```mermaid
flowchart TD
    U[Pesan Pengguna] --> P["session/prompt.rs:290,411<br/>run_agent_turn"]
    P --> R["agent_turn/mod.rs:198<br/>resolve_agent(workspace, agent_name)"]
    R --> C["agent_turn/mod.rs:235 -> context.rs:15<br/>prepare_turn_context"]
    C --> C1["Base prompt:<br/>agent.prompt ?? select_model_prompt(provider, model)<br/>(context.rs:26-29)"]
    C1 --> C2["Blok konteks berurutan:<br/>env -> workspace_documents -> available_skills -> instructions<br/>-> mcp -> soul -> user_memory -> living_memory -> knowledge_index<br/>-> system-reminder (context.rs:35-116)"]
    C2 --> C3["Prune & compact history:<br/>prune_tool_outputs + compact_session_history_with_subagents<br/>(context.rs:118-134)"]
    C3 --> C4["build_chat_messages_from_history(sys_prompt, effective_history)<br/>+ OCR / @mention (context.rs:153-307)"]
    C4 --> H1["Plugin hook:<br/>experimental.chat.system.transform<br/>(agent_turn/mod.rs:248-269)"]
    H1 --> TD["Filter tool per agent & model +<br/>plugin::apply_tool_definition_hooks<br/>(mod.rs:295-309; tool-runtime/src/lib.rs:136)"]
    TD --> PRE["Pre-turn compaction jika<br/>prev_input_tokens >= compaction_threshold<br/>(mod.rs:339-364)"]
    PRE --> LOOP["Step loop: for _step in 0..agent.steps<br/>(mod.rs:382)"]
    LOOP --> REB["Jika _step > 0:<br/>prune_tool_outputs + compact_session_history_with_subagents<br/>+ rebuild build_chat_messages_from_history (mod.rs:389-407)"]
    REB --> STEER["Inject steer inbox +<br/>jika is_last_step tambah MAXIMUM STEPS REACHED<br/>(mod.rs:409-442)"]
    STEER --> H2["Plugin hook: chat.params & chat.headers<br/>(mod.rs:484-530)"]
    H2 --> REQ["POST {base_url}/chat/completions (stream: true)<br/>(mod.rs:544-549)"]
    REQ --> ERR{HTTP 400 overflow?}
    ERR -- Ya --> OVF["run_compaction_llm_call / emergency_compact_messages<br/>lalu retry sekali (mod.rs:644-701)"]
    ERR -- Tidak --> SSE["consume_chat_completion_response<br/>+ extract <think>...</think> (mod.rs:914-936)"]
    SSE --> TC{Ada tool_calls?}
    TC -- Tidak --> FIN["finish=length -> Continue. (maks 2x)<br/>finish=stop -> finalize_agent_turn (mod.rs:1022-1199)"]
    TC -- Ya --> DL["execute_step_tool_calls (tool_exec.rs:15)<br/>DoomLoopDetector.check_and_record (tool_exec.rs:167)<br/>jika trigger -> ask_permission('doom_loop')"]
    DL --> MID["Mid-turn compaction jika<br/>step_ctx >= compaction_threshold (mod.rs:1149-1178)"]
    MID --> LOOP
```

Komponen pendukung di luar loop utama:
- **Doom-loop detector:** `core/arunika-llm-runtime/src/session/doom_loop.rs:1-56` (`threshold = 3` panggilan tool berurutan dengan nama & argumen kanonik identik; tidak memicu untuk panggilan berselang-seling).
- **Compaction LLM runner:** `core/arunika-llm-runtime/src/session/agent_turn/compact_runner.rs:25-65` (memakai prompt agent internal `compaction`, hingga 4 iterasi penyusutan `drop_oldest`).
- **Compaction & pruning rules:** `core/arunika-llm-runtime/src/session/compaction.rs:29-115` (`prune_tool_outputs`: lindungi 2 turn user terakhir, `PRUNE_PROTECT = 40_000`, `PRUNE_MINIMUM = 20_000`, `PRUNE_PROTECTED_TOOLS = &["skill"]`; diganti placeholder `"[Old tool result content cleared]"` di `context.rs:362`).
- **Subagent & title/summary:** `core/arunika-llm-runtime/src/session/agent_turn/subagent.rs:1-100`, `core/arunika-llm-runtime/src/session/title.rs:58-63`, `core/arunika-llm-runtime/src/session/summary.rs:1-120`.

---

## 2. Tabel Semua Sumber Teks Prompt

### A. File `.txt` di `core/arunika-llm-runtime/src/session/prompt/`

| Sumber (Baris / Byte) | Dipakai oleh | Kapan masuk | Posisi di request akhir | Statis / Dinamis |
|---|---|---|---|---|
| `default.txt` (66 / 9972) | `select_model_prompt` fallback (`agent.rs:753`) | Tiap giliran (jika model tidak cocok cabang lain & agent tidak punya `prompt`) | Awal `messages[0]` (system) | Statis |
| `anthropic.txt` (105 / 8259) | `claude` / `anthropic` (`agent.rs:734-735`) | Tiap giliran | Awal `messages[0]` (system) | Statis |
| `codex.txt` (79 / 7471) | `codex` (`agent.rs:736-737`) | Tiap giliran | Awal `messages[0]` (system) | Statis |
| `copilot-gpt-5.txt` (143 / 14389) | `gpt-5` atau `copilot`+`gpt` (`agent.rs:738-739`) | Tiap giliran | Awal `messages[0]` (system) | Statis |
| `gpt.txt` (107 / 9392) | `gpt-`, `o1`, `o3`, `o4` (`agent.rs:740-741`) | Tiap giliran | Awal `messages[0]` (system) | Statis |
| `gemini.txt` (155 / 15529) | `gemini` (`agent.rs:742-743`) | Tiap giliran | Awal `messages[0]` (system) | Statis |
| `kimi.txt` (72 / 7126) | `kimi` (`agent.rs:744-745`) | Tiap giliran | Awal `messages[0]` (system) | Statis |
| `trinity.txt` (97 / 7801) | `trinity` (`agent.rs:746-747`) | Tiap giliran | Awal `messages[0]` (system) | Statis |
| `meta.txt` (62 / 5536) | `llama` atau `meta` (`agent.rs:748-749`) | Tiap giliran | Awal `messages[0]` (system) | Statis (mengandung `{{MODEL_NAME}}` mentah!) |
| `beast.txt` (147 / 11230) | `beast` (`agent.rs:750-751`) | Tiap giliran | Awal `messages[0]` (system) | Statis |
| `plan.txt` (26 / 1510) | Agent `plan` (`agent.rs:286-293`) | Tiap giliran saat agent = `plan` | Awal `messages[0]` (system), **menggantikan** `default.txt`/per-model | Statis |
| `plan-mode.txt` (70 / 4620) | `plan_reminder_for_turn` non-Anthropic (`agent.rs:766-768`) | Tiap giliran saat agent = `plan` | Akhir `messages[0]` dalam `<system-reminder>` (`context.rs:111-115`) | Statis (mengandung `${planInfo}` mentah!) |
| `plan-reminder-anthropic.txt` (67 / 4125) | `plan_reminder_for_turn` Anthropic (`agent.rs:764-765`) | Tiap giliran saat agent = `plan` + model/provider Anthropic | Akhir `messages[0]` dalam `<system-reminder>` (`context.rs:111-115`) | Statis |
| `build-switch.txt` (5 / 238) | `plan_reminder_for_turn` (`agent.rs:770-771`) | Saat `prev_agent == Some("plan")` dan `agent == "build"` | Akhir `messages[0]` dalam `<system-reminder>` (`context.rs:111-115`) | Statis (kondisional perpindahan mode) |
| `explore.txt` (18 / 923) | Agent subagent `explore` (`agent.rs:301-308`) | Saat subagent `explore` dipanggil | Awal `messages[0]` (system) subagent | Statis |
| `compaction.txt` (5 / 635) | Agent internal `compaction` (`agent.rs:309-316`, `compact_runner.rs:53-62`) | Saat kompaksi LLM berjalan | `messages[0]` (system) request kompaksi | Statis |
| `title.txt` (44 / 2164) | Agent internal `title` (`agent.rs:317-324`, `title.rs:58-63`) | Sekali saat auto-title sesi | `messages[0]` (system) request title | Statis |
| `summary.txt` (11 / 659) | Agent internal `summary` (`agent.rs:325-332`) | Saat endpoint summarize sesi dipanggil | `messages[0]` (system) request summary | Statis |

### B. String Prompt yang Ditulis Langsung di Rust

| Sumber (`path:baris`) | Dipakai oleh | Kapan masuk | Posisi | Statis / Dinamis |
|---|---|---|---|---|
| `<env>` (`context.rs:35-49`) | `prepare_turn_context` | Tiap giliran | Tepat setelah base prompt | **Dinamis (jam `HH:MM` berubah tiap menit!)** |
| `<workspace_documents>` (`doc_locator.rs:99-114`) | `prepare_turn_context` (`context.rs:51-54`) | Tiap giliran jika ada maks 25 dokumen | Setelah `<env>` | Dinamis (isi folder) |
| `<available_skills>` (`skill.rs:90-103`) | `prepare_turn_context` (`context.rs:56-63`) | Tiap giliran jika skill ditemukan | Setelah `<workspace_documents>` | Dinamis (daftar skill) |
| `Instructions from: ...` (`instructions.rs:119-128`) | `prepare_turn_context` (`context.rs:65-68`) | Tiap giliran jika `AGENTS.md`/`CLAUDE.md`/config ada | Setelah `<available_skills>` | Dinamis (isi file) |
| `<mcp_instructions>` (`mcp.rs:321-350`) | `prepare_turn_context` (`context.rs:70-73`) | Tiap giliran jika config MCP punya instruksi | Setelah `instructions` | Dinamis (config MCP) |
| `<soul>` (`context.rs:75-80`) | `prepare_turn_context` | Tiap giliran jika `~/.arunika/memories/SOUL.md` tidak kosong | Setelah `<mcp_instructions>` | Dinamis (budget 800 char) |
| `<user_memory>` (`context.rs:82-87`) | `prepare_turn_context` | Tiap giliran jika `~/.arunika/memories/USER.md` tidak kosong | Setelah `<soul>` | Dinamis (budget 1.200 char) |
| `<living_memory>` (`context.rs:89-96`) | `prepare_turn_context` | Tiap giliran jika `.arunika/MEMORY.md` (atau migrasi legacy) tidak kosong | Setelah `<user_memory>` | Dinamis (budget 2.000 char) |
| `<knowledge_index>` (`context.rs:98-104`) | `prepare_turn_context` | Tiap giliran jika knowledge notes aktif | Setelah `<living_memory>` | Dinamis (budget 1.200 char) |
| `<system-reminder>` (`context.rs:106-115`) | `prepare_turn_context` | Saat `plan_reminder_for_turn` mengembalikan `Some` | Akhir `messages[0]` (system) | Dinamis (tergantung agent/model/prev_agent) |
| `"[Old tool result content cleared]"` (`context.rs:362`) | `build_chat_messages_from_history` | Saat tool output ditandai `time.compacted` | Menggantikan isi message `role: "tool"` | Dinamis (setelah pruning) |
| `MAXIMUM STEPS REACHED...` (`agent_turn/mod.rs:437-442`) | Step loop | Hanya saat `is_last_step` | Pesan `role: "system"` tambahan di akhir `step_messages` | Dinamis (kondisional) |
| `"Continue."` (`agent_turn/mod.rs:1049`) | Step loop | Saat `finish_reason == "length"` (maks 2x) | Pesan `role: "user"` tambahan | Statis (kondisional) |
| Prompt struktur ringkasan (`compaction.rs:202-205`) | `build_compaction_llm_messages` | Saat kompaksi LLM berjalan | Pesan `role: "user"` terakhir request kompaksi | Statis |
| OCR & `@mention` (`context.rs:201-277`) | `prepare_turn_context` | Saat ada lampiran gambar atau `@file` | Di-append ke `user_turn_msg` | Dinamis |

### C. Deskripsi Tool (`core/arunika-tool-runtime/src/`)

- **38 file `.txt` aktif** via `include_str!("prompt/...")`: `apply_patch.txt` (`apply_patch.rs:36`), `bash.txt` (`bash.rs:39`), `excel_com.txt` / `word_com.txt` / `ppt_com.txt` (`doc_com.rs:133,178,200`), `excel_read.txt` / `word_read.txt` / `ppt_read.txt` / `pdf_read.txt` (`doc_read.rs:12,26,40,54`), `edit.txt` (`edit.rs:12`), `glob.txt` (`glob.rs:11`), `governance.txt` (`governance.rs:10`), `grep.txt` (`grep.rs:12`), `image_ocr.txt` (`image_ocr.rs:13`), `lsp.txt` (`lsp.rs:14`), `open_document_app.txt` (`open_app.rs:11`), `plan-enter.txt` / `plan-exit.txt` (`plan.rs:10,24`), `question.txt` (`question.rs:10`), `read.txt` (`read.rs:17`), `reconcile.txt` (`reconcile.rs:37`), `skill.txt` (`skill.rs:11`), `sop.txt` (`sop.rs:762`), `synthesize.txt` (`synthesize.rs:8`), `task.txt` (`task.rs:8,41`), `telegram.txt` (`telegram.rs:9`), `todowrite.txt` (`todo.rs:10`), `webfetch.txt` (`webfetch.rs:13`), `websearch.txt` (`websearch.rs:23`), `write.txt` (`write.rs:12`), `zen_{search,order,edit,shift,receipt,drawer,adjust_stock,void}.txt` (`zen.rs:277-496`).
- **1 file `.txt` yatim (tidak pernah di-`include_str!`):** `core/arunika-tool-runtime/src/prompt/browse-website.txt`.
- **Deskripsi inline JSON di Rust (tanpa `.txt`):** `memory_search` (`memory.rs:11`), `memory` (`memory.rs:59`), `graph_{query,path,affected,explain,report}` (`graph/tools.rs:5-78`), `tasks` (`tasks.rs:8`), `grid_ir` (`grid.rs:16`), `word_ir` (`word.rs:15`), `deck_ir` (`deck.rs:16`), `pdf_ir` (`pdf.rs:13`), `invalid` (`lib.rs:281-295`).
- Semua deskripsi tool masuk pada **setiap step** dalam `req_body["tools"]` (kecuali `is_last_step` yang menyetel `tool_choice: "none"` di `mod.rs:473-475`), difilter oleh `agent.is_tool_allowed(name)` dan `tool_definition_allowed_for_model(name, model_id)` (`mod.rs:304-307`; `agent.rs:441-446`).

---

## 3. Aturan Pemilihan Prompt per Model (`select_model_prompt`)

Lokasi: `core/arunika-llm-runtime/src/session/agent.rs:731-756`. Urutan `if/else` sangat menentukan hasil (first-match-wins), dan **dilewati sepenuhnya** jika `agent.prompt.is_some()` (`context.rs:26-29`), termasuk untuk agent bawaan `plan` (`agent.rs:286-293`).

| Prioritas | Kondisi (`p = provider_id.to_lowercase()`, `m = model_id.to_lowercase()`) | File terpilih | Catatan anomali / salah cocok |
|---:|---|---|---|
| 1 | `m.contains("claude") \|\| p.contains("anthropic")` | `anthropic.txt` | — |
| 2 | `m.contains("codex")` | `codex.txt` | Menangkap `gpt-5.2-codex` sebelum cabang `gpt-5` |
| 3 | `m.contains("gpt-5") \|\| (p.contains("copilot") && m.contains("gpt"))` | `copilot-gpt-5.txt` | `(openai, gpt-5)` dan `(codex, gpt-5.6-terra)` jatuh ke prompt Copilot programming assistant, bukan `gpt.txt` |
| 4 | `m.contains("gpt-") \|\| m.contains("o1") \|\| m.contains("o3") \|\| m.contains("o4")` | `gpt.txt` | `gpt-4.1` masuk ke `gpt.txt` (bukan `beast.txt` seperti di opencode v1.19.6) |
| 5 | `m.contains("gemini")` | `gemini.txt` | Cocok juga untuk ID tanpa tanda `-` |
| 6 | `m.contains("kimi")` | `kimi.txt` | Tidak memeriksa `provider_id` `moonshot`/`moonshotai` (berbeda dari opencode v1.19.6) |
| 7 | `m.contains("trinity")` | `trinity.txt` | — |
| 8 | `m.contains("llama") \|\| m.contains("meta")` | `meta.txt` | **Salah cocok potensial:** substring `"meta"` cocok ke model/ID apa pun yang mengandung kata `"meta"` (mis. `metamorphic`, `metadata`). File berisi `{{MODEL_NAME}}` mentah yang tidak pernah diganti |
| 9 | `m.contains("beast")` | `beast.txt` | **Hampir tidak pernah tercapai:** di opencode v1.19.6 `beast.txt` dipakai untuk `gpt-4`/`o1`/`o3`, tetapi di Arunika `gpt-`/`o1`/`o3` sudah tertangkap di cabang #4 |
| 10 | `else` | `default.txt` | **Satu-satunya cabang** yang membawa aturan ArtCraft, `open_document_app`, `Level 1/2`, `[CANVAS]`, dan `<think>` |

Hasil pemetaan kombinasi audit (untuk agent `build` vs `plan`):
- `(anthropic, claude-sonnet)` → `build`: `anthropic.txt`; `plan`: `plan.txt` + `plan-reminder-anthropic.txt`
- `(openai, gpt-5)` → `build`: `copilot-gpt-5.txt`; `plan`: `plan.txt` + `plan-mode.txt`
- `(openai, gpt-4.1)` → `build`: `gpt.txt`; `plan`: `plan.txt` + `plan-mode.txt`
- `(google, gemini-2.5-pro)` → `build`: `gemini.txt`; `plan`: `plan.txt` + `plan-mode.txt`
- `(moonshot, kimi-k2)` → `build`: `kimi.txt`; `plan`: `plan.txt` + `plan-mode.txt`
- `(unknown, model-asing)` → `build`: `default.txt`; `plan`: `plan.txt` + `plan-mode.txt`

---

## 4. Urutan Blok System Prompt, Budget, & Penemuan `AGENTS.md`/`CLAUDE.md`

### Urutan Blok di `messages[0]` (`context.rs:26-115`)
1. Base template (`agent.prompt` atau `select_model_prompt`) — statis
2. `<env>` (Working directory, Platform, Today's date, **Current local time: `HH:MM`**) — **dinamis per menit**
3. `<workspace_documents>` (maks 25 file dokumen di folder aktif) — opsional
4. `<available_skills>` (`tool-runtime/src/skill.rs:26-45,90-103`) — opsional
5. `Instructions from: <path>` (`session/instructions.rs:58-128`) — opsional
6. `<mcp_instructions>` (`tool-runtime/src/mcp.rs:321-350`) — opsional
7. `<soul source="~/.arunika/memories/SOUL.md">` — opsional
8. `<user_memory source="~/.arunika/memories/USER.md">` — opsional
9. `<living_memory source=".arunika/MEMORY.md" workspace="...">` — opsional (fallback migrasi dari `ARUNIKA.md` & `LIVING-MEMORY.txt` di `arunika/memory.rs:123-160`)
10. `<knowledge_index>` (`arunika/memory.rs:35-65`, maks 24 item) — opsional
11. `<system-reminder>` (output `plan_reminder_for_turn`) — opsional

### Budget Karakter & Pemotongan (`core/arunika-contracts/src/memory.rs:14-19,116`)
| Konstanta | Nilai (char) | Dipakai di |
|---|---:|---|
| `SOUL_CHAR_BUDGET` | `800` | `arunika/memory.rs:19-21` |
| `USER_MEMORY_CHAR_BUDGET` | `1_200` | `arunika/memory.rs:27-29` |
| `WORKSPACE_MEMORY_CHAR_BUDGET` | `2_000` | `context.rs:91`, `arunika/memory.rs:123-160` |
| `KNOWLEDGE_INDEX_CHAR_BUDGET` | `1_200` | `context.rs:99`, `arunika/memory.rs:35-65` |
| `MEMORY_ENTRY_MAX_CHARS` | `240` | Validasi entri tunggal |
| `COMPACTION_CLIP_CHARS` | `2_000` | `compaction.rs:160` (dipakai saat merangkum riwayat) |

Fungsi pemotong `clip_with_budget(raw, max_chars)` didefinisikan di `core/arunika-contracts/src/memory.rs:116` dan di-re-export di `core/arunika-llm-runtime/src/arunika/memory.rs:10`.

### Urutan Pencarian `AGENTS.md` / `CLAUDE.md` (`session/instructions.rs:58-115`)
1. **Walk up dari `workspace_dir` ke root `.git`** (atau berhenti di `workspace_dir` jika bukan repo git): tiap direktori mengecek `AGENTS.md`; hanya jika tidak ada/kosong ia fallback ke `CLAUDE.md`. Deduplikasi lewat `canonicalize().to_lowercase()`.
2. **File global (berbeda dari opencode v1.19.6):** memeriksa ketiga kandidat secara berurutan — `~/.config/arunika/AGENTS.md`, `~/.arunika/AGENTS.md`, `~/.config/opencode/AGENTS.md` — dan **memasukkan semuanya yang ada** (bukan berhenti pada kecocokan pertama!). Hanya jika ketiga kandidat tidak ada, fallback ke `~/.claude/CLAUDE.md`.
3. **Config `arunika.json` key `instructions`:** path lokal relatif/absolut dimuat; URL `http://` atau `https://` **dilewati** (`instructions.rs:99-103`).

### Urutan Pencarian Skill & Agent Kustom
- **Skill (`tool-runtime/src/skill.rs:26-40`):** `.arunika/skills`, `.opencode/skills`, `.claude/skills` (workspace), lalu `~/.arunika/skills`, `~/.config/opencode/skills`, `~/.claude/skills` (global).
- **Agent markdown (`session/agent.rs:649-656`):** `.opencode/agent`, `.opencode/agents`, `.arunika/agent`, `.arunika/agents`, lalu override JSON di `arunika.json` key `agent` (`agent.rs:674-696`).

---

## 5. Titik Ekstensi (Plugin Hooks)

Semua hook dijalankan oleh `core/arunika-tool-runtime/src/plugin.rs` sebagai subprocess eksternal (`.exe`/`.com`/`.cmd`/`.bat`/`.ps1`/Node `.js/.mjs/.cjs/.ts/.mts`, timeout `10_000 ms`, `plugin.rs:10,240-290`).

| Hook | Lokasi pemanggilan | Apa yang bisa diubah |
|---|---|---|
| `experimental.chat.system.transform` | `agent_turn/mod.rs:248-269` | Mengganti seluruh `ctx.sys_prompt` (gabung array `system` dengan `\n\n`) |
| `tool.definition` | `tool-runtime/src/lib.rs:136`, `plugin.rs:487-527` | Mengubah `description` & `parameters` tiap tool |
| `chat.params` | `agent_turn/mod.rs:484-512` | Mengubah `temperature`, `topP`, `topK`, `maxOutputTokens`, dan merge `options` ke `req_body` |
| `chat.headers` | `agent_turn/mod.rs:514-530` | Menambah HTTP header request ke provider |
| `tool.execute.before` / `after` | `plugin.rs:431-485` | Memodifikasi argumen sebelum atau output setelah eksekusi tool |
| `shell.env` | `plugin.rs:529-557` | Menyuntikkan env vars ke shell |
| `command.execute.before` | `plugin.rs:558-575` | Menambah `parts` sebelum slash command |

**Siapa yang mendaftarkannya:**
- Pencarian direktori (`plugin.rs:75-86`): `.arunika/plugin`, `.opencode/plugin` (wajib trusted hash di `trusted-plugins.json` atau `ARUNIKA_ALLOW_WORKSPACE_PLUGINS=1`, `plugin.rs:148-172`), lalu `~/.arunika/plugin` dan `~/.config/opencode/plugin`.
- **Pencarian grep di seluruh `core/**/*.rs` menemukan 0 plugin Rust bawaan yang mendaftarkan `experimental.chat.system.transform`.** `builtin_auth_plugins()` (`plugin.rs:27-41`) hanya berisi daftar auth/OAuth/API key provider.

---

## 6. Perbandingan: Arunika vs `opencode v1.19.6` vs `opencode HEAD`

| Aspek | Arunika (`3eca37f4`) | opencode `v1.19.6` (`f4e363c8`) | opencode HEAD (`525d80a1`) |
|---|---|---|---|
| Prompt dasar | Satu file berbeda per model; `default.txt` saja yang memuat aturan domain Arunika (`agent.rs:731-756`) | Satu file berbeda per model via `SystemPrompt.provider()` (`packages/opencode/src/session/system.ts:28-50`) | **Satu prompt dasar 16 baris** untuk semua model + placeholder `${OPENCODE_TOOL_GUIDANCE}` (`packages/core/src/session/runner/prompt/system.txt:1-16`, `system-prompt.ts:15-38`) |
| Kustomisasi per model | Mengganti seluruh file prompt (`context.rs:26-29`) | Mengganti seluruh file prompt (`system.ts:28-50`, `llm/request.ts:60-65`) | Plugin opt-in mode `override`/`append`/`after-first-line` (`packages/core/src/plugin/optimize.ts:22-96`); mis. `anthropic.txt` 2 baris, `kimi.txt` 1 baris |
| Tanggal / waktu di prompt | Tanggal **dan jam `HH:MM`** ditaruh di awal `<env>` (`context.rs:30-49`) | Hanya tanggal `new Date().toDateString()` di `environment()` (`system.ts:81-87`) | Tanggal & env sebagai **delta instruksi** ter-hash (`packages/core/src/instructions/builtins.ts:27-71`, `instructions/index.ts:144-160`) |
| Reminder plan/build | Ditempel di akhir **system prompt** (`context.rs:106-115`) | Bagian sintetis di **pesan user terakhir** (`packages/opencode/src/session/reminders.ts:15-89`) | Instruksi agent sebagai delta key `core/agent` dengan teks `active`/`inactive`/`changed` (`packages/core/src/instructions/agent.ts:12-52`) |
| Penemuan `AGENTS.md`/`CLAUDE.md` | Walk up ke git root; **semua** global kandidat yang ada di-stack; URL dilewati (`instructions.rs:58-115`) | Kecocokan pertama menang untuk global & project; mendukung URL HTTP(S) (`packages/opencode/src/session/instruction.ts:109-165`) | Service terpisah `InstructionDiscovery` + `ConfigInstructionPlugin` + `SessionCwdInstructions` (`instruction-discovery.ts:1-120`, `config/plugin/instruction.ts:24-119`, `session/cwd-instructions.ts:20-119`), dengan watcher & patch diff |
| Pergantian `{{MODEL_NAME}}` | Tidak diganti di `meta.txt:1,59` | Diganti lewat `.replaceAll("{{MODEL_NAME}}", name)` (`system.ts:30-31`) | Tidak pakai `{{MODEL_NAME}}`; file `meta.txt` & `meta-ember.txt` bebas placeholder (`plugin/optimize.ts:55-64`) |
| Pergantian `${planInfo}` | Tidak diganti di `plan-mode.txt:5` | Diganti lewat `PLAN_MODE.replace("${planInfo}", ...)` (`reminders.ts:80-83`) | Dipindah ke mekanisme agent/command (`plugin/command.ts:30-46`) |
| Agent internal | `compaction`, `title`, `summary`, `explore` (`agent.rs:301-332`), salinan 0-diff/4-diff dari v1.19.6 | `generate`, `compaction`, `explore`, `summary`, `title` (`packages/opencode/src/agent/agent.ts:12-16`) | Built-in command & request kind terpisah (`model-request.ts:458-461`, `plugin/command.ts:13-35`) |
| Hook `system.transform` | Dipanggil di `agent_turn/mod.rs:248-269`; 0 registrant bawaan | Dipanggil di `llm/request.ts:69-79`; menjaga `header` tetap di `system[0]` | `ctx.session.hook("context"/"compaction"/"generate", ...)` (`plugin/optimize.ts:134-137`) |
| Guardrail struktur | Belum ada skrip cek path dokumen prompt | Belum ada di v1.19.6 | Skrip otomatis `packages/desktop/scripts/{arch-check,file-size,folder-shape}.sh` |

---

## 7. Temuan & Masalah (FAKTA vs DUGAAN)

### FAKTA (terbukti oleh path:baris & output perintah)
1. **Aturan inti Arunika terisolasi di `default.txt`:** `open_document_app`, `excel_com`/`word_com`/`ppt_com`, `Level 1`, `ArtCraft`, `[CANVAS]`, dan `<think>` hanya muncul di `default.txt:4-30` di antara seluruh 18 file di `session/prompt/*.txt`. Pengecualian kecil: `foundation models` juga ada di `kimi.txt:8`. Akibatnya, semua model yang dikenali (`claude`, `gpt-5`, `gpt-4.1`, `gemini`, `kimi`, `codex`, `llama`, `trinity`) dan seluruh giliran agent `plan` **tidak menerima** aturan inti itu dari system prompt base.
2. **Aturan domain parsial bocor lewat mekanisme lain:** `open_document_app.txt:1-7`, `excel_com.txt:1-25`, `word_com.txt:1-16`, `ppt_com.txt:1-14`, `bash.txt:1-7`, `sop.txt:5`, `synthesize.txt:2-11`, dan `<workspace_documents>` (`doc_locator.rs:99-114`) tetap menyuntikkan sebagian aturan ArtCraft/COM/Level-2 ke semua model yang mendapat definisi tool tersebut.
3. **Cache-busting per menit di awal system prompt:** `context.rs:30-49` menyisipkan `Current local time: HH:MM` tepat setelah base prompt, sehingga prefix prompt berubah setiap menit dan merusak prompt caching provider. Bukti nyata (`dump_prompt_audit_matrix`, `unknown__model-asing__build`): `t0=19:13:08` vs `t1=19:14:09` → `same=false`, `first_diff_byte=10181` dari `13809` byte (`DIFF_LINE 73`: `- Current local time: 19:13` / `+ Current local time: 19:14`), memutus cache untuk seluruh blok setelah `<env>` dan seluruh riwayat percakapan.
4. **Pergantian agent mengubah system prompt:** `context.rs:106-115` menempel `<system-reminder>` ke `sys_prompt` (bukan ke pesan user seperti `opencode v1.19.6` `reminders.ts:28-89`), sehingga beralih `build ↔ plan` membatalkan cache prefix seluruh system prompt.
5. **Template warisan `opencode v1.19.6` yang masih bercorak coding:** perbandingan langsung dengan `scratch/opencode-v1.19.6` menunjukkan 5 file identik (`build-switch.txt`, `plan.txt`, `compaction.txt`, `summary.txt`, `title.txt` — 0 diff entries), dan 7 file nyaris identik (`gpt.txt` 6 diff, `codex.txt` 8 diff, `beast.txt` 10 diff, `gemini.txt` 14 diff, `trinity.txt` 16 diff, `plan-mode.txt` 6 diff, `explore.txt` 4 diff). Hit kata kunci coding vs dokumen: `default.txt` (`0 coding / 42 doc`), sedangkan `codex.txt` (`11/0`), `gemini.txt` (`12/1`), `gpt.txt` (`10/1`), `trinity.txt` (`8/1`), `copilot-gpt-5.txt` (`4/0`), `beast.txt` (`3/0`).
6. **Placeholder & path upstream yang tidak pernah diisi/diganti:**
   - `meta.txt:1,59`: `{{MODEL_NAME}}` mentah + `https://arunika.ai/docs` (`meta.txt:60`) yang menyalin `https://opencode.ai/docs`.
   - `plan-mode.txt:5`: `${planInfo}` mentah.
   - `plan-reminder-anthropic.txt:10,33,49,58`: path hardcoded `/Users/aidencline/.claude/plans/happy-waddling-feigenbaum.md`, serta nama tool `AskUserQuestion` dan `ExitPlanMode` (di Arunika tool-nya `question` dan `plan_exit`).
   - `gpt.txt:6`: menyuruh memakai `multi_tool_use.parallel` (tidak ada di tool list Arunika).
7. **Referensi usang pasca Memory Batch 1:**
   - `default.txt:16` masih menyebut tag `<knowledge_base>` (kode produksi di `context.rs:101` memakai `<knowledge_index>`).
   - `default.txt:66` masih menyebut `.arunika/ARUNIKA.md` (kode produksi di `context.rs:93` memakai `.arunika/MEMORY.md`).
8. **Kontradiksi nada & identitas:** `copilot-gpt-5.txt:1-3` memerintahkan *"Keep your answers short and impersonal"* dan mengaku *"expert AI programming assistant"*, bertentangan dengan `default.txt:46` & `kimi.txt:25` yang hangat dan berfokus dokumen.
9. **Cabang `select_model_prompt` bermasalah:** `beast.txt` tidak pernah tercapai untuk `gpt-4`/`o1`/`o3` (sudah tertangkap di cabang `gpt-`/`o1`/`o3`/`o4`), `gpt-5` diarahkan ke `copilot-gpt-5.txt`, dan `m.contains("meta")` rawan false-match.
10. **File yatim:** `core/arunika-tool-runtime/src/prompt/browse-website.txt` tidak dirujuk `include_str!` mana pun.
11. **Koreksi false-positive mojibake:** pemeriksaan UTF-8 langsung terhadap 9 file prompt per model memastikan `mojibake=False` (smart quotes/en-dash UTF-8 valid; sebelumnya sempat tampak rusak hanya karena pembacaan ANSI default PowerShell 5.1).

### DUGAAN (belum diukur langsung di runtime provider)
1. Penurunan hit-rate prompt cache nyata (biaya & latensi TTFT) akibat `Current local time: HH:MM` belum diukur lewat telemetry billing provider — **tidak terverifikasi** secara finansial.
2. Seberapa sering model non-`default` benar-benar gagal memanggil `open_document_app` atau `excel_com` akibat absennya aturan `default.txt` belum diuji lewat benchmark eval — **tidak terverifikasi**.

### Usulan Perbaikan Berprioritas (BELUM DIKERJAKAN)
| Prioritas | Usulan | Estimasi Dampak |
|---|---|---|
| **P0** | Pecah prompt mengikuti pola `opencode HEAD`: satu `base.txt` Arunika (±20–40 baris berisi identitas, ArtCraft, `open_document_app`, hierarki Level 1/2, `[CANVAS]`, `<think>`, aturan nada) yang **selalu dipakai semua model**, lalu overlay pendek per model (2–10 baris) | Tinggi: menutup kesenjangan aturan domain pada 100% model & memangkas ribuan token prompt coding tak relevan |
| **P0** | Pindahkan `Current local time: HH:MM` keluar dari prefix `messages[0]` (cukup tanggal harian di `<env>`, atau taruh waktu real-time di suffix pesan user / delta instruksi) | Tinggi: prefix system prompt stabil sepanjang hari → prompt caching provider bekerja penuh |
| **P0** | Perbaiki bug konten statis: ganti `{{MODEL_NAME}}` di `meta.txt`, `${planInfo}` di `plan-mode.txt`, path `/Users/aidencline/...` & tool names di `plan-reminder-anthropic.txt`, `multi_tool_use.parallel` di `gpt.txt`, serta `<knowledge_base>` & `ARUNIKA.md` di `default.txt` | Sedang–Tinggi: menghilangkan kebingungan tool & kebocoran identitas upstream |
| **P1** | Pindahkan `<system-reminder>` plan/build dari `sys_prompt` ke bagian sintetis pesan user (seperti `opencode v1.19.6` `reminders.ts`) dan tetap sertakan aturan inti Arunika saat mode `plan` | Sedang: menjaga cache saat pindah agent |
| **P1** | Rapikan `select_model_prompt` (`agent.rs:731-756`): perbaiki urutan/regex (`meta`, `beast`, `gpt-5` vs `copilot-gpt-5`), cek provider `moonshot`/`moonshotai` untuk Kimi | Sedang: mencegah salah cocok prompt |
| **P2** | Hapus file yatim `browse-website.txt` dan putuskan apakah global `AGENTS.md` harus first-match-wins (seperti `opencode v1.19.6`) atau stack semua file | Rendah: kebersihan repo & prediktabilitas instruksi |

---

## 8. Tabel Pemilik & Panduan Perubahan

### Pemilik Otoritas
| Domain | File / Crate Pemilik |
|---|---|
| Isi teks prompt dasar & per model | `core/arunika-llm-runtime/src/session/prompt/*.txt` |
| Pemilihan prompt per model & reminder plan/build | `core/arunika-llm-runtime/src/session/agent.rs` (`select_model_prompt`, `plan_reminder_for_turn`) |
| Perakitan blok system prompt & riwayat chat | `core/arunika-llm-runtime/src/session/agent_turn/context.rs` (`prepare_turn_context`, `build_chat_messages_from_history`) |
| Step loop, hook request, overflow retry | `core/arunika-llm-runtime/src/session/agent_turn/mod.rs` |
| Penemuan `AGENTS.md` / `CLAUDE.md` | `core/arunika-llm-runtime/src/session/instructions.rs` |
| Budget memori & pemotongan teks | `core/arunika-contracts/src/memory.rs` + `core/arunika-llm-runtime/src/arunika/memory.rs` |
| Kompaksi & pruning tool output | `core/arunika-llm-runtime/src/session/compaction.rs` + `agent_turn/compact_runner.rs` |
| Deskripsi tool & hook plugin eksternal | `core/arunika-tool-runtime/src/prompt/*.txt`, `tool-runtime/src/*.rs`, `tool-runtime/src/plugin.rs` |
| Blok `<workspace_documents>` | `core/arunika-engine/src/files/doc_locator.rs` |

### Mau Mengubah X → Sentuh File Y
| Perubahan yang diinginkan | File yang disentuh |
|---|---|
| Menambah/mengubah aturan domain untuk model fallback | `core/arunika-llm-runtime/src/session/prompt/default.txt` |
| Mengubah pemetaan model → file prompt | `core/arunika-llm-runtime/src/session/agent.rs` (`select_model_prompt`) |
| Mengubah urutan blok `<env>` / `<living_memory>` / `<knowledge_index>` / `<system-reminder>` | `core/arunika-llm-runtime/src/session/agent_turn/context.rs` |
| Mengubah batas karakter `SOUL.md`, `USER.md`, `MEMORY.md`, `knowledge_index` | `core/arunika-contracts/src/memory.rs` |
| Mengubah pencarian `AGENTS.md`/`CLAUDE.md` | `core/arunika-llm-runtime/src/session/instructions.rs` |
| Menambah/mengubah instruksi sebuah tool | `core/arunika-tool-runtime/src/prompt/<tool>.txt` (atau `.rs` inline untuk `memory`/`graph`/`tasks`/`*_ir`) |
| Mengubah cara plugin eksternal memodifikasi prompt atau params | `core/arunika-tool-runtime/src/plugin.rs` + `core/arunika-llm-runtime/src/session/agent_turn/mod.rs` |
| Mengubah ambang doom-loop | `core/arunika-llm-runtime/src/session/doom_loop.rs` |
| Mengubah ambang pruning/compaction | `core/arunika-llm-runtime/src/session/compaction.rs` + `agent_turn/compact_runner.rs` |

---

## 9. Usulan Guardrail Ringan

Terinspirasi dari `packages/desktop/scripts/arch-check.sh` di clone `opencode-head`, tambahkan skrip verifikasi ringan (mis. `scripts/check-prompt-map.mjs` atau `scripts/check-prompt-map.ps1`, tidak di-implementasikan di audit ini) yang dijalankan di CI/pre-push saat `docs/prompt-system-map.md` atau `session/prompt/**` berubah:
1. Ekstrak semua pola `` `core/...:123` `` atau `` `core/...:123-456` `` dari `docs/prompt-system-map.md`.
2. Pastikan setiap path ada di disk dan total baris file >= nomor baris tertinggi yang dirujuk.
3. Fail jika ada file `.txt` di `core/arunika-tool-runtime/src/prompt/` yang tidak dirujuk `include_str!` mana pun, atau jika ada file di `core/arunika-llm-runtime/src/session/prompt/` yang mengandung placeholder mentah (`{{MODEL_NAME}}`, `${planInfo}`) atau path `/Users/`.
