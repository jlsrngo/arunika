# Laporan Inventaris Backend `opencode` `v1.19.6` vs `core/arunika-engine/src`

- **Referensi `opencode`:** tag `v1.19.6` (commit `f4e363c829`), direktori `packages/opencode/src`
- **Target Arunika:** `core/arunika-engine/src` (beserta crate yang di-reexport/wire langsung: `core/arunika-llm-runtime/src` dan `core/arunika-tool-runtime/src`)
- **Status:** `ada` | `sebagian` | `belum ada`

---

## 1. `agent/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Built-in agents (`build`, `plan`, `general`, `explore`) | Empat agent utama/subagent dengan mode (`primary`/`subagent`), system prompt, dan permission ruleset terpisah. | **ada** | `agent/agent.ts:140-218` | `core/arunika-llm-runtime/src/session/agent.rs:186-258` |
| Hidden internal agents (`compaction`, `title`, `summary`) | Agent internal tersembunyi untuk merangkum konteks, membuat judul sesi, dan ringkasan diff. | **ada** | `agent/agent.ts:219-264` | `core/arunika-llm-runtime/src/session/agent.rs` (`compaction`/`title`/`summary` dengan prompt + `DENY_ALL_RULES`), `agent_turn/compact_runner.rs`, `session/title.rs` (`title_agent_prompt`, `generate_title_with_agent`), `session/summary.rs` (`resolve_agent(workspace, "summary")`) |
| Custom agent loading & merging | Memuat dan meng-override agent dari `cfg.agent` serta markdown `{agent,agents}/**/*.md` (`model`, `temperature`, `topP`, `steps`, `permission`, `disable`). | **ada** | `agent/agent.ts:267-294`, `config/agent.ts:11-59` | `core/arunika-llm-runtime/src/session/agent.rs` (markdown `{agent,agents}/**/*.md` + override `cfg.agent`: `model`, `mode`, `temperature`, `topP`, `steps`/`maxSteps`, `permission`, `prompt`, `disable`), `agent_turn/mod.rs` (`temperature`/`topP` diteruskan ke request & hook `chat.params`) |
| Subagent permission derivation | Menurunkan aturan parent (`external_directory`, `deny`) ke subagent dan memblokir rekursi `task`/`todowrite` secara dinamis. | **ada** | `agent/subagent-permissions.ts:14-27` | `core/arunika-llm-runtime/src/session/agent_turn/subagent.rs:217-420`, `agent_turn/mod.rs:200-220`, `session/agent.rs:104-131` (deny rules parent + `inheritedDenyRules` diwariskan, batas depth & concurrency, blokir `task`/`todowrite` via rules agent) |

## 2. `permission/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Wildcard & ruleset evaluation | Mengevaluasi aturan `allow`/`ask`/`deny` dengan wildcard matching (`findLast`) dan menggabungkan ruleset default, agent, serta sesi. | **ada** | `permission/index.ts:28-38, 178-202` | `core/arunika-engine/src/permission/mod.rs:122-194` |
| Pending request & `once`/`always`/`reject` | Menahan eksekusi tool via `Deferred`/`oneshot`, memancarkan `permission.asked`/`replied`, dan menyimpan izin `always` per sesi di memori. | **ada** | `permission/index.ts:67-167`, `handlers/permission.ts:10-40` | `core/arunika-engine/src/permission/mod.rs:92-120, 204-290` |
| `external_directory` & `doom_loop` | Meminta izin saat tool mengakses path luar workspace atau saat tool call identik berulang `>= 3` kali berturut-turut. | **ada** | `tool/external-directory.ts:15-45`, `tool/shell.ts:264-280`, `session/processor.ts:353-380` | `core/arunika-tool-runtime/src/lib.rs:296-313`, `core/arunika-llm-runtime/src/session/agent_turn.rs:633-660` |
| Config permission override | Meng-override ruleset permission dari `opencode.json` (termasuk ekspansi `~/` dan `$HOME/`). | **ada** | `permission/index.ts:178-202`, `config/config.ts:550-560` | `core/arunika-engine/src/permission/mod.rs` (`config_rules_for_workspace` + `parse_config_text` JSONC, `rules_from_config` + `expand_permission_pattern` untuk `~`, `~/`, `$HOME`, `$HOME/`) |

## 3. `question/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Pending question lifecycle | Menyimpan pertanyaan aktif di memori, memancarkan `question.asked`/`replied`/`rejected`, dan menunggu jawaban via `Deferred`/`oneshot`. | **ada** | `question/index.ts:42-157` | `core/arunika-engine/src/question/mod.rs:16-150` |
| HTTP endpoints & tool wiring | Menyediakan endpoint `/question`, `/question/:id/reply`, `/question/:id/reject` serta integrasi ke `question` dan `plan_exit`. | **ada** | `handlers/question.ts:8-53`, `tool/question.ts:14-44`, `tool/plan.ts:30-46` | `core/arunika-engine/src/question/mod.rs:27-59`, `core/arunika-engine/src/host.rs:40-51` |

## 4. `tool/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Tool registry, schema wrapper & truncator | Validasi argumen tool, pemotongan output panjang otomatis, filter tool per model (`apply_patch` vs `edit`/`write`), dan hook `tool.definition`. | **ada** | `tool/tool.ts:99-181`, `tool/registry.ts:209-340`, `session/tools.ts:41-134` | `core/arunika-tool-runtime/src/lib.rs:139-250`, `json_repair.rs`, `truncator.rs`, `plugin.rs:302-335`, `core/arunika-llm-runtime/src/session/agent.rs:353-370` (filter model `gpt-*` non-oss/non-gpt-4 memakai `apply_patch`, selain itu `edit`/`write`) |
| Built-in tools (`read`, `write`, `edit`, `apply_patch`, `glob`, `grep`, `bash`, `task`, `todowrite`, `webfetch`, `websearch`, `question`, `skill`, `lsp`, `plan_exit`) | Seluruh 15 tool inti yang digunakan agent untuk baca/tulis file, patch, pencarian, shell, subagent, todo, web, skill, LSP, dan plan exit. | **ada** (+ tool tambahan Arunika: `plan_enter`, `doc_read`, `doc_com`, `image_ocr`, `zen`, `sop`, `reconcile`, `synthesize`, `governance`, `telegram`, `tasks`) | `tool/registry.ts:232-248`, `tool/*.ts` | `core/arunika-tool-runtime/src/lib.rs:144-175` |
| `execute` / Code Mode | Sandbox runtime untuk mengeksekusi MCP tools secara terprogram saat `experimentalCodeMode` aktif. | **ada** (sandbox Rhai, bukan JS) | `tool/code-mode.ts:12-230`, `tool/registry.ts:246, 305-308` | `core/arunika-tool-runtime/src/code_mode.rs:14-240` (script Rhai terbatas dengan batas output/timeout; aktif lewat config/env saat MCP tool tersedia) |
| `invalid` fallback tool | Tool fallback ketika argumen pemanggilan tool dari LLM gagal melewati validasi schema. | **ada** | `tool/invalid.ts:4-21`, `tool/registry.ts:232` | `core/arunika-tool-runtime/src/lib.rs:242-260`, `core/arunika-llm-runtime/src/session/agent_turn/tool_exec.rs:120-140` (fallback `invalid` saat repair argumen gagal) |

## 5. `session/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Main agent loop & per-step history reload | Loop multi-step dengan batas `steps` + `MAX_STEPS_PROMPT`, reload history tiap step, streaming LLM, eksekusi tool, dan abort. | **ada** | `session/prompt.ts:1052-1347`, `session/message-v2.ts:596-673`, `session/processor.ts:98-707` | `core/arunika-llm-runtime/src/session/agent_turn.rs:36-850`, `model.rs` |
| Compaction & pruning (`overflow`, `/summarize`, `PRUNE_PROTECT`) | Deteksi overflow token, compaction otomatis/manual (`/summarize`), dan pemangkasan output tool lama (`PRUNE_PROTECT = 40_000`). | **ada** | `session/compaction.ts:203-582`, `session/overflow.ts:8-32` | `core/arunika-llm-runtime/src/session/compaction.rs:12-20`, `summary.rs:14-190`, `agent_turn/context.rs:128-135`, `agent_turn/mod.rs:400,628-640` (pruning `PRUNE_PROTECT`/`PRUNE_MINIMUM` wired) |
| Retry / exponential backoff | Retry hingga 5 kali dengan jittered exponential backoff serta membaca header `retry-after` / `retry-after-ms`. | **ada** | `session/retry.ts:26-207`, `session/processor.ts:674-688` | `core/arunika-llm-runtime/src/session/retry.rs`, `agent_turn/mod.rs:518-830` (retry 5x + jitter + header, terpasang di loop) |
| System prompt selection per model & context blocks | Memilih prompt spesifik model (`claude`, `gpt`, `gpt-astra`, `codex`, `gemini`, `beast`, `meta`, `kimi`, `trinity`) dan menyuntikkan `<available_skills>` serta `<mcp_instructions>`. | **ada** | `session/system.ts:28-138`, `session/llm/request.ts:59` | `core/arunika-llm-runtime/src/session/agent.rs:619-643`, `agent_turn/context.rs:60-90`, `session/instructions.rs`, `core/arunika-tool-runtime/src/mcp.rs:89-140` (prompt per model + skills + `<mcp_instructions>` + instructions workspace) |
| Title, summary/diff, todo, fork, revert/unrevert, children, status | Penamaan judul otomatis, ringkasan diff sesi, todo per sesi, fork history, revert/unrevert, daftar child session, dan status `busy`/`idle`. | **ada** | `session/session.ts:691-732`, `revert.ts:38-125`, `summary.ts:82-144`, `todo.ts:29-68`, `status.ts:26-50` | `core/arunika-engine/src/session/mod.rs:36-260`, `core/arunika-llm-runtime/src/session/title.rs`, `summary.rs` |

## 6. `snapshot/`, `patch/`, `storage/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| `snapshot/` (git tree snapshots & cleanup) | Snapshot bare-repo git terpisah (`track`, `patch`, `restore`, `revert`, `diff`, `diffFull`) beserta pembersihan berkala per jam. | **ada** | `snapshot/index.ts:57-807` | `core/arunika-engine/src/snapshot/mod.rs` (`track`, `patch`, `restore`, `revert`, `diff`, `diffFull`, `cleanup`, `cleanup_all`, `start_cleanup_task` per jam di-wire di `lib.rs`) + `files.rs` baseline file (`capture_baseline_before_write`, `compute_workspace_diffs`, `handle_revert`/`accept`) |
| `patch/` (`apply_patch` parser & applicator) | Parser `*** Begin Patch` / `*** End Patch` (Add/Delete/Update/Move) dan pencocokan 4-pass `seekSequence`. | **ada** | `patch/index.ts:103-684` | `core/arunika-tool-runtime/src/apply_patch.rs` |
| `storage/` (JSON file store + SQLite) | Penyimpanan JSON per key dengan lock reentrant, migrasi legacy (`MIGRATIONS`), dan tabel SQLite Drizzle untuk session/todo/project. | **sebagian** | `storage/storage.ts:63-313` | `core/arunika-engine/src/session/session.rs:10-215` (`sessions-store.json` + backup + migrasi dari `Arunika-local.db` via `scripts/migrate-sqlite-to-json.cjs`; store JSON generik per key/SQLite Drizzle belum) |

## 7. `server/` & `bus/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| HTTP API + Basic Auth + CORS + Static UI | Server HTTP utama dengan Basic Auth (`OPENCODE_SERVER_PASSWORD`), CORS, penyajian UI statis, dan OpenAPI `/doc`. | **ada** | `server/server.ts:56-225`, `server/auth.ts:17-48`, `httpapi/server.ts:120-321` | `core/arunika-engine/src/lib.rs:48-270` (Basic Auth/CORS/static UI), `core/arunika-engine/src/openapi.rs` (OpenAPI 3.1 `/doc` & `/api/doc`) |
| SSE event streams (`/event`, `/global/event`) & event bus | Broadcast event real-time (`server.connected`, `heartbeat`, event session/permission/question/file) ke client. | **ada** | `bus/global.ts:4-22`, `event-v2-bridge.ts:12-71`, `handlers/event.ts:25-99`, `handlers/global.ts:25-58` | `core/arunika-engine/src/lib.rs:125-127, 203-236`, `core/arunika-engine/src/session/message.rs` |
| PTY WebSocket (`/pty/*`) | Terminal interaktif PTY melalui WebSocket dengan auth token/ticket. | **ada** | `groups/pty.ts:29-150`, `authorization.ts:101-153` | `core/arunika-engine/src/pty/mod.rs` (manajer PTY persisten + REST `/api/pty*` + SSE `/api/pty/:id/stream`, WebSocket `/pty/:id/connect` dengan frame replay/meta/input + `connect-token` single-use 60 detik via `x-arunika-ticket`/`x-opencode-ticket`, bypass auth ticket di `lib.rs`), test tiket + upgrade WS |
| mDNS local discovery | Publikasi layanan Bonjour `opencode.local` di jaringan lokal. | **ada** | `server/mdns.ts:6-46`, `server/server.ts:155-170` | `core/arunika-engine/src/mdns.rs:10-225` (advertise `arunika.local` via UDP multicast saat bind non-loopback; domain dapat diubah via `ARUNIKA_MDNS_DOMAIN`) |

## 8. `mcp/`, `plugin/`, `lsp/`, `skill/`, `command/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| `mcp/` (stdio/HTTP/SSE + OAuth + catalog) | Client MCP lokal & remote, alur OAuth (`mcp-auth.json`), serta registrasi tool/resource/prompt MCP ke LLM. | **ada** | `mcp/index.ts:204-948`, `mcp/auth.ts:37-161`, `mcp/catalog.ts:42-143`, `mcp/oauth-*.ts` | `core/arunika-tool-runtime/src/mcp.rs` (stdio + remote StreamableHTTP/SSE, discovery & eksekusi tool dengan pagination `nextCursor`, `prompts/list`/`prompts/get`, `resources/list`/`resources/read` + `make_mcp_resource_key`, `instructions`/`<mcp_instructions>`, `mcp-auth.json` + PKCE OAuth start/callback + Bearer injection), `core/arunika-engine/src/lib.rs` (`/api/mcp`, `/api/mcp/resources*`, `/api/mcp/:name/auth*`) |
| `plugin/` (loader & hook system) | Loader plugin lokal/npm, 12 built-in auth plugins, dan sistem hook (`tool.execute.before/after`, `chat.*`, `command.execute.before`, `shell.env`, dll). | **sebagian** | `plugin/index.ts:42-297`, `plugin/loader.ts:86-200`, `plugin/shared.ts:12-306` | `core/arunika-tool-runtime/src/plugin.rs` (plugin executable native dari `.arunika/plugin`, `.opencode/plugin`, `~/.arunika/plugin`, `~/.config/opencode/plugin`; hook `tool.execute.before/after`, `tool.definition`, `shell.env`, `chat.message`, `chat.params`, `chat.headers`, `experimental.chat.system.transform`); loader npm/JS/TS & 12 built-in auth plugin belum |
| `lsp/` (38 configs, auto-install, JSON-RPC, auto-diagnostics) | 38 config language server + auto-install, klien JSON-RPC stdio, tool `lsp`, dan auto-diagnostics pada `edit`/`write`/`apply_patch`. | **sebagian** | `lsp/lsp.ts:98-478`, `lsp/client.ts:123-250+`, `lsp/server.ts:80-1980+`, `tool/lsp.ts:23-102` | `core/arunika-tool-runtime/src/lsp.rs:76-200,453-725` (registry 38+ server + fallback PATH, klien JSON-RPC stdio, tool `lsp`), auto-diagnostics wired di `edit.rs:388`, `write.rs:74`, `apply_patch.rs:463`; auto-install server belum |
| `skill/` (`SKILL.md` discovery & tool) | Penemuan `SKILL.md` (`.opencode`, `.claude`, `.agents`, URL), parsing frontmatter, injeksi `<available_skills>`, dan tool `skill`. | **ada** | `skill/index.ts:21-346`, `skill/discovery.ts:49-135`, `tool/skill.ts:8-69` | `core/arunika-tool-runtime/src/skill.rs`, `core/arunika-engine/src/host.rs:97-99` |
| `command/` (slash commands & expansion) | Built-in `init`/`review`, custom `.opencode/command/*.md`, MCP prompts, ekspansi `$1`/`$ARGUMENTS`, dan eksekusi shell inline (`` !`cmd` ``). | **ada** | `command/index.ts:46-157`, `session/prompt.ts:1356-1481`, `config/command.ts:13-39` | `core/arunika-llm-runtime/src/session/command.rs` (built-in `init`/`review`, custom markdown + config `command`, `$1`/`$ARGUMENTS`, `expand_shell_substitutions`, `list_commands_with_mcp`, `resolve_slash_command_async`), `session/prompt.rs`, `core/arunika-tool-runtime/src/mcp.rs` (`list_mcp_prompts`/`get_mcp_prompt` + `ToolExecutor` contract), `core/arunika-engine/src/session/mod.rs` (`/api/command` async dengan MCP prompts) |

## 9. `config/`, `provider/`, `auth/`, `project/`, `worktree/`, `share/`, `sync/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| `config/` (10-layer JSONC + variable substitution) | Load JSONC 10 lapis prioritas (remote, global, project, `.opencode`, env, managed/MDM) + substitusi `{env:VAR}` dan `{file:path}`. | **sebagian** | `config/config.ts:46-599`, `config/parse.ts:8-61`, `config/variable.ts:34-91`, `config/managed.ts:11-69` | `core/arunika-llm-runtime/src/provider/config.rs` (JSONC komentar/trailing comma/BOM, `{env:}`/`{file:}`, merge global + `OPENCODE_CONFIG` + ancestor/workspace `.opencode`/`.arunika` `.json`/`.jsonc` + `OPENCODE_CONFIG_DIR` + `OPENCODE_CONFIG_CONTENT` + `managed_config_dir`; remote `.well-known` & org account config belum) |
| `provider/` & `auth/` (catalog, custom loaders, transform, error, `auth.json`) | Katalog `models.dev`, custom provider loaders, normalisasi pesan/schema/reasoning (`ProviderTransform`), klasifikasi error (`parseAPICallError`), dan penyimpanan credential (`auth.json`). | **ada** (arsitektur Rust + Local-CLI Bridge) | `provider/provider.ts:148-1950`, `provider/transform.ts:1-1925`, `provider/error.ts:7-195`, `provider/auth.ts:105-228`, `auth/index.ts:10-95` | `core/arunika-llm-runtime/src/provider/` (`catalog.rs`, `oauth.rs`, `local_cli.rs`, `cloud_manager.rs`), `bridge/` (`mod.rs`, `schema.rs`), `cred_store.rs` |
| `project/` (`Project`, `InstanceStore`, `Vcs`) | Resolusi project ID/VCS, cache multi-instance per direktori, dan tracking git `branch`/`diff`/`apply`. | **ada** | `project/project.ts:106-450+`, `project/instance-store.ts:37-150+`, `project/vcs.ts:202-423` | `core/arunika-llm-runtime/src/provider/config.rs:507-640` (ID project per worktree + cache instance, `vcs_info` git nyata, `POST /vcs/apply`), `core/arunika-llm-runtime/src/provider/mod.rs:197-202` |
| `worktree/` | Membuat, mendaftar, menghapus, dan me-reset git worktree terisolasi per task/workspace. | **ada** | `worktree/index.ts:119-600+` | `core/arunika-engine/src/worktree/mod.rs:18-260` (`/api/experimental/worktree*`) |
| `share/` | Session sharing (`share()` di `v1.19.6` sudah *discontinued*, `unshare()` hanya membersihkan field lokal). | **belum ada** | `share/session.ts:6-43` | — |
| `sync/` | Dokumen desain event-sourcing `SyncEvent` (belum ada implementasi `.ts` di `sync/`). | **belum ada** | `sync/README.md:1-179` | — |

## 10. Modul Backend Lain (`src/`)

| Modul `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| `acp/` | Implementasi Agent Client Protocol (`@agentclientprotocol/sdk`) untuk koneksi editor/IDE eksternal (session, permission, tool, usage). | **ada** | `acp/agent.ts:1-95`, `acp/service.ts:1-1226`, `acp/*.ts` | `core/arunika-engine/src/acp/mod.rs` (JSON-RPC `initialize`, `authenticate`, `session/new`, `session/load`, `session/list`, `session/prompt`, `session/cancel`, `session/set_mode`, `session/set_model`, `session/fork`, `session/close`, `permission/reply`, streaming `session/update` + `session/request_permission` via stdio loop & SSE `GET /api/acp/events`, plus `POST /api/acp`) |
| `control-plane/` | Multi-workspace CRUD, `sessionWarp` antar workspace, adapter registry (`worktree`), dan sinkronisasi SSE remote. | **belum ada** | `control-plane/workspace.ts:1-966`, `control-plane/adapters/*.ts` | — |
| `account/` | Login akun/device-code polling, organisasi aktif, dan remote config per organisasi. | **belum ada** | `account/account.ts:1-40+` | — |
| `background/` | Wrapper job queue background per instance (`@opencode-ai/core/background-job`). | **ada** | `background/job.ts:18-37` | `core/arunika-engine/src/background/mod.rs:100-499` (`EngineBackgroundState` per workspace: `list`/`get`/`start`/`extend`/`wait`/`promote`/`wait_for_promotion`/`cancel`), wired di `lib.rs:33,68`; belum diekspos lewat HTTP |
| `format/` | Auto-formatter kode terintegrasi pada bootstrap instance dan endpoint `/formatter`. | **ada** | `format/index.ts:21-40+`, `project/bootstrap.ts:53` | `core/arunika-tool-runtime/src/format.rs` (`formatter_status`, `format_file`, config `formatter` disabled/custom override untuk `rustfmt`/`prettier`/`gofmt`/`ruff`), auto-format wired di `write.rs`, `edit.rs`, `apply_patch.rs`, serta `core/arunika-engine/src/format/mod.rs` (`/api/formatter`, `/api/formatter/file`) |
| `ide/` | Deteksi IDE (VS Code/Cursor/Windsurf/VSCodium) dan installer ekstensi. | **ada** | `ide/index.ts:6-40+` | `core/arunika-engine/src/ide/mod.rs` (deteksi IDE aktif, `already_installed`, daftar 5 IDE terpasang, `install_extension`, `/api/ide`, `POST /api/ide/install`) |
| `image/` | Resize/decode/validasi batas ukuran gambar via WASM (`photon-node`). | **sebagian** (Arunika fokus OCR gambar) | `image/image.ts:1-40+` | `core/arunika-tool-runtime/src/image_ocr.rs` |
| `installation/` | Info versi/channel, `USER_AGENT`, dan cek pembaruan aplikasi. | **ada** | `installation/index.ts:18-40+` | `core/arunika-engine/src/installation/mod.rs` (`version`, `channel`, `is_local`, `user_agent`, `detect_method`, `/api/installation`), `core/arunika-engine/src/desktop.rs:74-75` (`check-updates` pakai `installation::user_agent`), `core/arunika-engine/src/lib.rs` (`ENGINE_VERSION`) |
