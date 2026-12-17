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

## 2. Status Keselarasan Arunika Saat Ini (Pasca Prioritas 1–3 `v1.19.6`)

- **Sudah selaras (Prioritas 1–3):**
  - Retry & exponential backoff (`session/retry.rs`)
  - Tool output pruning `PRUNE_PROTECT`/`PRUNE_MINIMUM` (`session/compaction.rs`)
  - Auto-diagnostics LSP (`lsp.rs` -> `edit.rs`, `write.rs`, `apply_patch.rs`)
  - Workspace config merging & permission override (`provider/config.rs`, `permission/mod.rs`)
  - Custom markdown agents & `config.agent` override (`session/agent.rs`)
  - Custom slash commands & `/api/command` (`session/command.rs`, `session/prompt.rs`)
  - MCP client stdio & StreamableHTTP/SSE + `/api/mcp` (`mcp.rs`, `agent_turn.rs`)
  - Git worktree (`/api/experimental/worktree*`), bare git snapshot (`snapshot/mod.rs`), formatter (`/api/formatter`), dan IDE detection (`/api/ide`).

## 3. Kandidat Gap Baru di `v2.6.0` (Untuk Batch Berikutnya)

| Fitur Baru `v2.6.0` | Lokasi di `opencode` `v2.6.0` | Relevansi untuk Arunika |
|---|---|---|
| `persistent-pty` / PTY WebSocket | `packages/core/src/persistent-pty/` | Terminal interaktif persisten di UI |
| `automation` / background jobs | `packages/core/src/automation.ts`, `packages/core/src/job.ts`, `session/background.ts` | Jadwal & background task agent |
| `instructions` / `cwd-instructions` | `packages/core/src/instruction-discovery.ts`, `session/cwd-instructions.ts` | Discovery `AGENTS.md`/`CLAUDE.md` per direktori kerja |
| `compaction-background` & `compaction-subagents` | `packages/core/src/session/compaction-*.ts` | Compaction non-blocking & ringkasan subagent |
| `acp` (Agent Client Protocol) | `packages/cli-rs/crates/acp/` | Koneksi IDE/editor eksternal |
| `pairing` & `remote-access` | `packages/server/src/pairing.ts`, `remote-access.ts` | Akses remote server engine |
