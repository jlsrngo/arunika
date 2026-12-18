# Laporan Delta Acuan `opencode` `v2.6.0` vs Arunika

- **Referensi baru:** `anomalyco/opencode` tag `v2.6.0` (commit `9399e28ed5`)
- **Referensi sebelumnya:** `v1.19.6` (`f4e363c829`)

## 1. Perubahan Arsitektur Utama di `v2.6.0`

1. **Migrasi ke Rust (`41.8%` repo):**
   - `packages/desktop/`: berpindah dari Electron/SolidJS ke stack desktop Rust (`rune` + workspace crates di `packages/desktop/crates/`).
   - `packages/ai-rs/`: crate Rust `opencode-ai`, `opencode-ai-replay`, `opencode-ai-bench` untuk fondasi LLM transport/streaming native.
   - `packages/cli-rs/`: CLI, TUI, ACP (`crates/acp`), API client (`crates/api`), plugin ABI (`crates/plugin-abi`), dan parity checker (`crates/parity`).
2. **Restrukturisasi Core & Server:**
   - `packages/opencode/` dipecah menjadi `packages/core/src/*` (runtime agent, session, tool, permission, mcp, worktree, formatter, automation, artifact, persistent-pty) dan `packages/server/src/*` (HTTP API, auth, pairing, remote-access, event-feed, workerd).

## 2. Status Keselarasan Arunika Saat Ini (Pasca Batch B1–B11)

- **Sudah selaras:**
  - Retry & exponential backoff (`session/retry.rs`, wired di `agent_turn/mod.rs`)
  - Tool output pruning `PRUNE_PROTECT`/`PRUNE_MINIMUM` (`session/compaction.rs`)
  - Auto-diagnostics LSP (`lsp.rs` -> `edit.rs`, `write.rs`, `apply_patch.rs`) + registry 38+ server
  - Workspace config merging (JSONC + `{env:}`/`{file:}`) & permission override (`provider/config.rs`, `permission/mod.rs`)
  - Custom markdown agents & `config.agent` override (`session/agent.rs`)
  - Custom slash commands & `/api/command` (`session/command.rs`, `session/prompt.rs`)
  - MCP client stdio & StreamableHTTP/SSE + `/api/mcp` + `<mcp_instructions>` (`mcp.rs`, `agent_turn/context.rs`)
  - Git worktree (`/api/experimental/worktree*`), bare git snapshot (`snapshot/mod.rs`), formatter (`/api/formatter`), dan IDE detection (`/api/ide`)
  - Persistent PTY manager + REST `/api/pty*` + SSE `/api/pty/:id/stream` (`pty/mod.rs`)
  - Automation scheduler + background job queue per instance (`automation/mod.rs`, `background/mod.rs`)
  - Discovery `AGENTS.md`/`CLAUDE.md` per direktori + global (`session/instructions.rs`)
  - Compaction subagent/background summary (`compaction.rs`, `agent_turn/compact_runner.rs`, `summary.rs`)
  - ACP JSON-RPC subset via stdio + `POST /api/acp` (`acp/mod.rs`)
  - Pairing & remote-access (`pairing/mod.rs`, `remote_access/mod.rs`)

## 3. Sisa Gap & Catatan Parsial `v2.6.0`

| Fitur Baru `v2.6.0` | Lokasi di `opencode` `v2.6.0` | Sisa di Arunika |
|---|---|---|
| `persistent-pty` / PTY WebSocket | `packages/core/src/persistent-pty/` | WebSocket + auth ticket belum; saat ini REST `/api/pty*` + SSE stream |
| `acp` (Agent Client Protocol) | `packages/cli-rs/crates/acp/` | Streaming event permission/tool/usage dari SDK penuh belum; saat ini JSON-RPC subset |
| `mcp` OAuth / resources / prompts / catalog | `packages/opencode/src/mcp/` | Client tool stdio/HTTP/SSE sudah ada; OAuth, resources/prompts, catalog belum |
| `plugin` npm/JS/TS & 12 built-in auth plugin | `packages/opencode/src/plugin/` | Loader executable native + hook utama sudah ada; loader npm/JS/TS & built-in auth plugin belum |
