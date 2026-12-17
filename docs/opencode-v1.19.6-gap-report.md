# Laporan Inventaris Backend `opencode` `v1.19.6` vs `core/arunika-engine/src`

- **Referensi `opencode`:** tag `v1.19.6` (commit `f4e363c829`), direktori `packages/opencode/src`
- **Target Arunika:** `core/arunika-engine/src` (beserta crate yang di-reexport/wire langsung: `core/arunika-llm-runtime/src` dan `core/arunika-tool-runtime/src`)
- **Status:** `ada` | `sebagian` | `belum ada`

---

## 1. `agent/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Built-in agents (`build`, `plan`, `general`, `explore`) | Empat agent utama/subagent dengan mode (`primary`/`subagent`), system prompt, dan permission ruleset terpisah. | **ada** | `agent/agent.ts:140-218` | `core/arunika-llm-runtime/src/session/agent.rs:186-221` |
| Hidden internal agents (`compaction`, `title`, `summary`) | Agent internal tersembunyi untuk merangkum konteks, membuat judul sesi, dan ringkasan diff. | **belum ada** (pakai fungsi non-agent) | `agent/agent.ts:219-264` | `core/arunika-llm-runtime/src/session/compaction.rs`, `title.rs`, `summary.rs` |
| Custom agent loading & merging | Memuat dan meng-override agent dari `cfg.agent` serta markdown `{agent,agents}/**/*.md` (`model`, `temperature`, `topP`, `steps`, `permission`, `disable`). | **belum ada** | `agent/agent.ts:267-294`, `config/agent.ts:11-59` | `core/arunika-llm-runtime/src/session/agent.rs:186-230` (hardcoded) |
| Subagent permission derivation | Menurunkan aturan parent (`external_directory`, `deny`) ke subagent dan memblokir rekursi `task`/`todowrite` secara dinamis. | **sebagian** | `agent/subagent-permissions.ts:14-27` | `core/arunika-llm-runtime/src/session/agent.rs:107-131` (rule statis, belum inherit dari parent) |

## 2. `permission/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Wildcard & ruleset evaluation | Mengevaluasi aturan `allow`/`ask`/`deny` dengan wildcard matching (`findLast`) dan menggabungkan ruleset default, agent, serta sesi. | **ada** | `permission/index.ts:28-38, 178-202` | `core/arunika-engine/src/permission/mod.rs:122-194` |
| Pending request & `once`/`always`/`reject` | Menahan eksekusi tool via `Deferred`/`oneshot`, memancarkan `permission.asked`/`replied`, dan menyimpan izin `always` per sesi di memori. | **ada** | `permission/index.ts:67-167`, `handlers/permission.ts:10-40` | `core/arunika-engine/src/permission/mod.rs:92-120, 204-290` |
| `external_directory` & `doom_loop` | Meminta izin saat tool mengakses path luar workspace atau saat tool call identik berulang `>= 3` kali berturut-turut. | **ada** | `tool/external-directory.ts:15-45`, `tool/shell.ts:264-280`, `session/processor.ts:353-380` | `core/arunika-tool-runtime/src/lib.rs:296-313`, `core/arunika-llm-runtime/src/session/agent_turn.rs:633-660` |
| Config permission override | Meng-override ruleset permission dari `opencode.json` (termasuk ekspansi `~/` dan `$HOME/`). | **belum ada** | `permission/index.ts:178-202`, `config/config.ts:550-560` | `core/arunika-engine/src/permission/mod.rs:52-90` (default ruleset statis) |

## 3. `question/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Pending question lifecycle | Menyimpan pertanyaan aktif di memori, memancarkan `question.asked`/`replied`/`rejected`, dan menunggu jawaban via `Deferred`/`oneshot`. | **ada** | `question/index.ts:42-157` | `core/arunika-engine/src/question/mod.rs:16-150` |
| HTTP endpoints & tool wiring | Menyediakan endpoint `/question`, `/question/:id/reply`, `/question/:id/reject` serta integrasi ke `question` dan `plan_exit`. | **ada** | `handlers/question.ts:8-53`, `tool/question.ts:14-44`, `tool/plan.ts:30-46` | `core/arunika-engine/src/question/mod.rs:27-59`, `core/arunika-engine/src/host.rs:40-51` |

## 4. `tool/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Tool registry, schema wrapper & truncator | Validasi argumen tool, pemotongan output panjang otomatis, filter tool per model (`apply_patch` vs `edit`/`write`), dan hook `tool.definition`. | **sebagian** | `tool/tool.ts:99-181`, `tool/registry.ts:209-340`, `session/tools.ts:41-134` | `core/arunika-tool-runtime/src/lib.rs:139-176`, `truncator.rs` (belum ada swap `apply_patch` khusus `gpt-*` & plugin hook) |
| Built-in tools (`read`, `write`, `edit`, `apply_patch`, `glob`, `grep`, `bash`, `task`, `todowrite`, `webfetch`, `websearch`, `question`, `skill`, `lsp`, `plan_exit`) | Seluruh 15 tool inti yang digunakan agent untuk baca/tulis file, patch, pencarian, shell, subagent, todo, web, skill, LSP, dan plan exit. | **ada** (+ tool tambahan Arunika: `plan_enter`, `doc_read`, `doc_com`, `image_ocr`, `zen`, `sop`, `reconcile`, `synthesize`, `governance`, `telegram`, `tasks`) | `tool/registry.ts:232-248`, `tool/*.ts` | `core/arunika-tool-runtime/src/lib.rs:144-175` |
| `execute` / Code Mode | Sandbox JS runtime untuk mengeksekusi MCP tools secara terprogram saat `experimentalCodeMode` aktif. | **belum ada** | `tool/code-mode.ts:12-230`, `tool/registry.ts:246, 305-308` | — |
| `invalid` fallback tool | Tool fallback ketika argumen pemanggilan tool dari LLM gagal melewati validasi schema. | **belum ada** (pakai `json_repair`) | `tool/invalid.ts:4-21`, `tool/registry.ts:232` | `core/arunika-tool-runtime/src/json_repair.rs` |

## 5. `session/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| Main agent loop & per-step history reload | Loop multi-step dengan batas `steps` + `MAX_STEPS_PROMPT`, reload history tiap step, streaming LLM, eksekusi tool, dan abort. | **ada** | `session/prompt.ts:1052-1347`, `session/message-v2.ts:596-673`, `session/processor.ts:98-707` | `core/arunika-llm-runtime/src/session/agent_turn.rs:36-850`, `model.rs` |
| Compaction & pruning (`overflow`, `/summarize`, `PRUNE_PROTECT`) | Deteksi overflow token, compaction otomatis/manual (`/summarize`), dan pemangkasan output tool lama (`PRUNE_PROTECT = 40_000`). | **sebagian** | `session/compaction.ts:203-582`, `session/overflow.ts:8-32` | `core/arunika-llm-runtime/src/session/compaction.rs:1-80`, `summary.rs` (compaction otomatis/manual ada; pruning `PRUNE_PROTECT` terpisah belum ada) |
| Retry / exponential backoff | Retry hingga 5 kali dengan jittered exponential backoff serta membaca header `retry-after` / `retry-after-ms`. | **sebagian** | `session/retry.ts:26-207`, `session/processor.ts:674-688` | `core/arunika-llm-runtime/src/session/agent_turn.rs:406-470` (hanya auto-heal retry untuk Local-CLI Bridge, belum general backoff) |
| System prompt selection per model & context blocks | Memilih prompt spesifik model (`claude`, `gpt`, `gpt-astra`, `codex`, `gemini`, `beast`, `meta`, `kimi`, `trinity`) dan menyuntikkan `<available_skills>` serta `<mcp_instructions>`. | **sebagian** | `session/system.ts:28-138`, `session/llm/request.ts:59` | `core/arunika-llm-runtime/src/session/agent.rs:232-258`, `agent_turn.rs:90-140` (per-model prompt & skills ada; `<mcp_instructions>` belum ada) |
| Title, summary/diff, todo, fork, revert/unrevert, children, status | Penamaan judul otomatis, ringkasan diff sesi, todo per sesi, fork history, revert/unrevert, daftar child session, dan status `busy`/`idle`. | **ada** | `session/session.ts:691-732`, `revert.ts:38-125`, `summary.ts:82-144`, `todo.ts:29-68`, `status.ts:26-50` | `core/arunika-engine/src/session/mod.rs:36-260`, `core/arunika-llm-runtime/src/session/title.rs`, `summary.rs` |

## 6. `snapshot/`, `patch/`, `storage/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| `snapshot/` (git tree snapshots & cleanup) | Snapshot bare-repo git terpisah (`track`, `patch`, `restore`, `revert`, `diff`, `diffFull`) beserta pembersihan berkala per jam. | **sebagian** | `snapshot/index.ts:57-807` | `core/arunika-engine/src/files.rs` (`capture_baseline_before_write`, `compute_workspace_diffs`, `handle_revert`/`accept` — berbasis baseline file di memori/disk, bukan git tree snapshot) |
| `patch/` (`apply_patch` parser & applicator) | Parser `*** Begin Patch` / `*** End Patch` (Add/Delete/Update/Move) dan pencocokan 4-pass `seekSequence`. | **ada** | `patch/index.ts:103-684` | `core/arunika-tool-runtime/src/apply_patch.rs` |
| `storage/` (JSON file store + SQLite) | Penyimpanan JSON per key dengan lock reentrant, migrasi legacy (`MIGRATIONS`), dan tabel SQLite Drizzle untuk session/todo/project. | **sebagian** | `storage/storage.ts:63-313` | `core/arunika-engine/src/session/session.rs:10-65` (`sessions-store.json` + migrasi dari `Arunika-local.db`) |

## 7. `server/` & `bus/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| HTTP API + Basic Auth + CORS + Static UI | Server HTTP utama dengan Basic Auth (`OPENCODE_SERVER_PASSWORD`), CORS, penyajian UI statis, dan OpenAPI `/doc`. | **ada** (kecuali OpenAPI `/doc`) | `server/server.ts:56-225`, `server/auth.ts:17-48`, `httpapi/server.ts:120-321` | `core/arunika-engine/src/lib.rs:48-270` |
| SSE event streams (`/event`, `/global/event`) & event bus | Broadcast event real-time (`server.connected`, `heartbeat`, event session/permission/question/file) ke client. | **ada** | `bus/global.ts:4-22`, `event-v2-bridge.ts:12-71`, `handlers/event.ts:25-99`, `handlers/global.ts:25-58` | `core/arunika-engine/src/lib.rs:125-127, 203-236`, `core/arunika-engine/src/session/message.rs` |
| PTY WebSocket (`/pty/*`) | Terminal interaktif PTY melalui WebSocket dengan auth token/ticket. | **belum ada** | `groups/pty.ts:29-150`, `authorization.ts:101-153` | — |
| mDNS local discovery | Publikasi layanan Bonjour `opencode.local` di jaringan lokal. | **belum ada** | `server/mdns.ts:6-46`, `server/server.ts:155-170` | — |

## 8. `mcp/`, `plugin/`, `lsp/`, `skill/`, `command/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| `mcp/` (stdio/HTTP/SSE + OAuth + catalog) | Client MCP lokal & remote, alur OAuth (`mcp-auth.json`), serta registrasi tool/resource/prompt MCP ke LLM. | **belum ada** | `mcp/index.ts:204-948`, `mcp/auth.ts:37-161`, `mcp/catalog.ts:42-143`, `mcp/oauth-*.ts` | — |
| `plugin/` (loader & hook system) | Loader plugin lokal/npm, 12 built-in auth plugins, dan sistem hook (`tool.execute.before/after`, `chat.*`, `command.execute.before`, `shell.env`, dll). | **belum ada** | `plugin/index.ts:42-297`, `plugin/loader.ts:86-200`, `plugin/shared.ts:12-306` | — |
| `lsp/` (38 configs, auto-install, JSON-RPC, auto-diagnostics) | 38 config language server + auto-install, klien JSON-RPC stdio, tool `lsp`, dan auto-diagnostics pada `edit`/`write`/`apply_patch`. | **sebagian** | `lsp/lsp.ts:98-478`, `lsp/client.ts:123-250+`, `lsp/server.ts:80-1980+`, `tool/lsp.ts:23-102` | `core/arunika-tool-runtime/src/lsp.rs` (JSON-RPC stdio client & tool `lsp` ada; auto-install 38 server & auto-diagnostics di `edit`/`write`/`apply_patch` belum ada) |
| `skill/` (`SKILL.md` discovery & tool) | Penemuan `SKILL.md` (`.opencode`, `.claude`, `.agents`, URL), parsing frontmatter, injeksi `<available_skills>`, dan tool `skill`. | **ada** | `skill/index.ts:21-346`, `skill/discovery.ts:49-135`, `tool/skill.ts:8-69` | `core/arunika-tool-runtime/src/skill.rs`, `core/arunika-engine/src/host.rs:97-99` |
| `command/` (slash commands & expansion) | Built-in `init`/`review`, custom `.opencode/command/*.md`, MCP prompts, ekspansi `$1`/`$ARGUMENTS`, dan eksekusi shell `!cmd`. | **belum ada** | `command/index.ts:46-157`, `session/prompt.ts:1356-1481`, `config/command.ts:13-39` | — |

## 9. `config/`, `provider/`, `auth/`, `project/`, `worktree/`, `share/`, `sync/`

| Fitur `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| `config/` (10-layer JSONC + variable substitution) | Load JSONC 10 lapis prioritas (remote, global, project, `.opencode`, env, managed/MDM) + substitusi `{env:VAR}` dan `{file:path}`. | **sebagian** | `config/config.ts:46-599`, `config/parse.ts:8-61`, `config/variable.ts:34-91`, `config/managed.ts:11-69` | `core/arunika-llm-runtime/src/provider/config.rs:1-214` (baca `arunika.json` & DB providers, belum multi-layer JSONC/`{env:}`) |
| `provider/` & `auth/` (catalog, custom loaders, transform, error, `auth.json`) | Katalog `models.dev`, custom provider loaders, normalisasi pesan/schema/reasoning (`ProviderTransform`), klasifikasi error (`parseAPICallError`), dan penyimpanan credential (`auth.json`). | **ada** (arsitektur Rust + Local-CLI Bridge) | `provider/provider.ts:148-1950`, `provider/transform.ts:1-1925`, `provider/error.ts:7-195`, `provider/auth.ts:105-228`, `auth/index.ts:10-95` | `core/arunika-llm-runtime/src/provider/` (`catalog.rs`, `oauth.rs`, `local_cli.rs`, `cloud_manager.rs`), `bridge/` (`mod.rs`, `schema.rs`), `cred_store.rs` |
| `project/` (`Project`, `InstanceStore`, `Vcs`) | Resolusi project ID/VCS, cache multi-instance per direktori, dan tracking git `branch`/`diff`/`apply`. | **sebagian** | `project/project.ts:106-450+`, `project/instance-store.ts:37-150+`, `project/vcs.ts:202-423` | `core/arunika-llm-runtime/src/provider/config.rs:215-260` (endpoint `/project`, `/path`, `/vcs` ada; multi-instance store & `vcs.apply` belum ada) |
| `worktree/` | Membuat, mendaftar, menghapus, dan me-reset git worktree terisolasi per task/workspace. | **belum ada** | `worktree/index.ts:119-600+` | — |
| `share/` | Session sharing (`share()` di `v1.19.6` sudah *discontinued*, `unshare()` hanya membersihkan field lokal). | **belum ada** | `share/session.ts:6-43` | — |
| `sync/` | Dokumen desain event-sourcing `SyncEvent` (belum ada implementasi `.ts` di `sync/`). | **belum ada** | `sync/README.md:1-179` | — |

## 10. Modul Backend Lain (`src/`)

| Modul `opencode` | Fungsi | Status Arunika | Rujukan `opencode` (`packages/opencode/src`) | Rujukan Arunika |
|---|---|---|---|---|
| `acp/` | Implementasi Agent Client Protocol (`@agentclientprotocol/sdk`) untuk koneksi editor/IDE eksternal (session, permission, tool, usage). | **belum ada** | `acp/agent.ts:1-95`, `acp/service.ts:1-1226`, `acp/*.ts` | — |
| `control-plane/` | Multi-workspace CRUD, `sessionWarp` antar workspace, adapter registry (`worktree`), dan sinkronisasi SSE remote. | **belum ada** | `control-plane/workspace.ts:1-966`, `control-plane/adapters/*.ts` | — |
| `account/` | Login akun/device-code polling, organisasi aktif, dan remote config per organisasi. | **belum ada** | `account/account.ts:1-40+` | — |
| `background/` | Wrapper job queue background per instance (`@opencode-ai/core/background-job`). | **belum ada** | `background/job.ts:18-37` | — |
| `format/` | Auto-formatter kode terintegrasi pada bootstrap instance dan endpoint `/formatter`. | **belum ada** | `format/index.ts:21-40+`, `project/bootstrap.ts:53` | — |
| `ide/` | Deteksi IDE (VS Code/Cursor/Windsurf/VSCodium) dan installer ekstensi. | **belum ada** | `ide/index.ts:6-40+` | — |
| `image/` | Resize/decode/validasi batas ukuran gambar via WASM (`photon-node`). | **sebagian** (Arunika fokus OCR gambar) | `image/image.ts:1-40+` | `core/arunika-tool-runtime/src/image_ocr.rs` |
| `installation/` | Info versi/channel, `USER_AGENT`, dan cek pembaruan aplikasi. | **sebagian** | `installation/index.ts:18-40+` | `core/arunika-engine/src/desktop.rs:74-75` (`check-updates`) |
