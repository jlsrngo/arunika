# Plan: Automation, MCP, and Pairing UI Integration

**Status: Complete** (merged to `main` via PR #2 at `d3effeac`, verified on local + GitHub Actions CI, and rebuilt `target\debug\arunika-ui.exe` on `2026-12-21`).

This plan covers connecting the remaining backend modules in `core/arunika-engine` and `core/arunika-tool-runtime` to the native GPUI UI (`ui/`), following the Strict Flat rules in `docs/DESIGN.md` and `docs/gpui-kit-ui-guidelines.md`.

## Answer on MCP Connectivity

**Yes.** The backend already implements an MCP client in `core/arunika-tool-runtime/src/mcp.rs` that connects Arunika to existing MCP servers (both local `stdio` commands and remote HTTP/SSE endpoints with optional OAuth):

- **Transports (`McpTransport`):**
  - `local`: `{ "type": "local", "command": ["npx", "..."], "environment": { ... } }`
  - `remote`: `{ "type": "remote", "url": "https://...", "headers": { ... } }`
- **Config sources loaded by `load_mcp_servers`:**
  - Global: `~/.config/arunika/arunika.json`, `~/.arunika/arunika.json`, `~/.config/opencode/opencode.json`
  - Workspace: `<workspace>/opencode.json`, `<workspace>/.opencode/opencode.json`, `<workspace>/arunika.json`, `<workspace>/.arunika/arunika.json`
  - Key used: `"mcp": { "<server-name>": { ... } }`
- **Already active today:** MCP prompts are merged into the chat `/` menu via `list_commands_with_mcp`.
- **Still missing in UI:** Adding/editing/toggling MCP server entries, viewing server connection status and discovered tools/resources, reading resource previews, and triggering OAuth login/logout.

---

## Architecture & UI Rules

- Keep `ui/` as a leaf crate with zero engine/MCP/scheduler logic.
- All colors via `cx.theme()` from `ui/themes/arunika.json` (Strict Flat, monochrome neutral palette, `shadow: false`).
- All engine/HTTP calls run asynchronously (`dispatch_json` / `spawn_blocking`), never blocking the UI thread.
- Keep `no-engine` tests passing after each batch (`cargo test -p arunika-ui --lib --no-default-features --features no-engine`).
- Strictly no comments in code files (`core/**`, `ui/**`).

---

## Batch 1 — MCP Servers, Tools, Resources & OAuth

**Placement:** New tab `MCP Servers` inside `Settings` (or inside *Connection Apps* sub-section if preferred).

**Backend endpoints:**
- `GET /api/mcp` — server statuses (`connected` / `disabled` / error) and discovered tool specs
- `GET /api/mcp/resources` — list MCP resources across enabled servers
- `POST /api/mcp/resources/read` — preview a selected resource payload
- `POST /api/mcp/:name/auth/start` — start OAuth flow for a remote server
- `GET /api/mcp/:name/auth/status` — check stored OAuth status (add route check if exposed via `lib.rs` only)
- `DELETE /api/mcp/:name/auth` — remove stored OAuth tokens (if exposed)
- Existing settings persistence via `patch_settings` (`{ "mcp": { ... } }`) so users can add/edit/enable/disable local or remote MCP servers directly from the UI without editing JSON manually.

**UI scope:**
1. Server list card (Layer 3 `secondary` inside Layer 2 `sidebar` container): name, transport badge (`Local` / `Remote`), status indicator, tool count, Enable/Disable toggle, OAuth Login/Disconnect button (for remote servers), Remove button.
2. Add/Edit MCP Server form:
   - Mode selector: `Local (stdio)` vs `Remote (HTTP/SSE)`.
   - Fields: Server Name, Command + Args (or URL), optional Env/Headers JSON/key-value rows, Timeout (ms).
   - Saves into `"mcp"` config via `patch_settings` and refreshes `GET /api/mcp`.
3. Discovered Tools & Resources panel:
   - Compact list of tools per server (`name`, `description`).
   - Resource browser with **Preview** button calling `POST /api/mcp/resources/read`.
4. Tests (`no-engine`): parser unit tests for `McpServerStatus`, `McpToolSpec`, `McpResourceSpec`, and add/toggle form validation.

---

## Batch 2 — Automation Scheduler

**Placement:** Either a `Schedules` sub-tab inside `Tasks` (recommended, keeps task workflows together) or a tab inside `Settings`.

**Backend endpoints (`core/arunika-engine/src/automation/mod.rs`):**
- `GET /api/automation` — list scheduled automations
- `POST /api/automation` — create automation (`name`, `prompt`, `directory`, `interval_secs >= 60`, `enabled`)
- `POST /api/automation/:id/toggle` — enable/disable
- `POST /api/automation/:id/run` — run immediately
- `DELETE /api/automation/:id` — delete automation

**UI scope:**
1. Summary header + **New Automation** button.
2. Create form: Name, Prompt, Workspace Folder (defaults to active workspace), Interval selector (`5m`, `15m`, `1h`, `6h`, `24h`, custom seconds `>= 60`).
3. List of automations (Layer 3 cards): name, interval badge (`tnum`), enabled toggle, `Last run` / `Next run` timestamps, last status/output snippet, **Run Now** button, **Delete** confirm button.
4. Tests (`no-engine`): parser/formatter tests for interval labels, next-run display, and validation (`interval_secs >= 60`).

---

## Batch 3 — Pairing & Remote Access

**Placement:** Section inside `Settings` -> `Messaging Apps` or a dedicated `Remote Access` / `Pairing` tab.

**Backend endpoints (`core/arunika-engine/src/pairing/mod.rs`):**
- `GET /api/pairing` — list active challenges & paired devices (`PublicPairedDevice`)
- `POST /api/pairing` (or `/api/pairing/create`) — generate one-time pairing code (`label`, `scopes`, `ttl_secs` 30–3600)
- `DELETE /api/pairing/:id` — revoke a single paired device
- `POST /api/remote-access/disable` — revoke/disable remote access globally

**UI scope:**
1. Pairing code generator card: Label input, TTL selector (`1m`, `5m`, `15m`, `1h`), scope checkboxes, **Generate Pairing Code** button.
2. Active challenge display: large monospace one-time code (`tnum`), copy button, expiry countdown/timestamp, attempts used (`x/5`).
3. Paired devices list: device name, token prefix, scopes badges, `Created` / `Last used`, **Revoke** button.
4. Global **Disable Remote Access** danger button with confirmation.
5. Security note: never display raw tokens after creation; only show `token_prefix`.
6. Tests (`no-engine`): parser tests for challenge/device lists and TTL validation.

---

## Batch 4 — Final Verification & Rebuild

1. [x] Run `cargo test -p arunika-ui --lib --no-default-features --features no-engine` (`52 passed; 0 failed`).
2. [x] Run `cargo test -p arunika-ui --lib` with default `engine` feature (local `57 passed; 0 failed`; PR #2 CI run `50728229284` `57 passed; 0 failed`).
3. [x] Backend routes unchanged — no backend route edits required.
4. [x] Rebuild `target\debug\arunika-ui.exe` (`cargo build -p arunika-ui --bin arunika-ui` succeeded in `6m 20s`, `86139904` bytes, `2026-12-21 11:43:39`).

---

## Final Implementation Decisions

1. **Tab placement:** `MCP Servers` moved into the *Workspace Settings* modal (`ui/src/panels/workspace_settings/mod.rs`, `mcp_model.rs`); `Automation` placed as a sub-tab in `Tasks` (`ui/src/pages/tasks/mod.rs`, `model.rs`); `Pairing & Remote Access` placed as a tab in `Settings` (`ui/src/pages/settings/mod.rs`, `model.rs`).
2. **PR merge:** All batches merged cleanly to `main` via PR #2 (`d3effeac`) with branch `feat/automation-mcp-pairing-ui` deleted.
