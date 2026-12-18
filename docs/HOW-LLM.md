# How LLM Runtime Works (`arunika-llm-runtime`)

## 1. `agent_turn` Lifecycle

1. **Host & Tool Registration**: `arunika-engine::ensure_runtime_registered()` registers `EngineLlmHost` and `ToolRuntime` via `arunika_llm_runtime::register_runtime(...)`.
2. **Context Assembly**:
   - Injects the `<env>` block (active folder, OS, date, weekday, local time).
   - Fetches workspace document summaries via `LlmHostContext::workspace_documents_block`.
   - Loads living memory (`.arunika/ARUNIKA.md`) via `arunika::memory`.
   - Loads active workspace knowledge via `LlmHostContext::active_knowledge`.
   - Extracts text from image attachments via `LlmHostContext::run_native_ocr`.
3. **Compaction & Context Budget**:
   - Before dispatching to the model, `session::compaction` checks conversation length.
   - When approaching token limits or encountering a context overflow error, `emergency_compact_messages` summarizes history automatically.
4. **Provider Routing & Local-CLI Bridge**:
   - `provider::config` resolves the active provider and `cred_store` performs OAuth token harvesting/refresh.
   - Requests route either to direct cloud providers or the Local-CLI Bridge (`127.0.0.1:20188` in `bridge/`) for `antigravity`, `claude`, `codex`, and `kiro` adapters.
5. **Tool-Call Orchestration**:
   - `agent_turn` retrieves tool schemas via `ToolExecutor::tool_definitions()`.
   - Each tool call passes through `ToolExecutor::repair_tool_args()`, is checked by `DoomLoopDetector`, and executes via `ToolExecutor::execute()`.
   - Tool outputs are bounded with `ToolExecutor::bound_output()` before being appended to `chat_messages`.
6. **Event Streaming & Persistence**:
   - Token deltas, reasoning states, and tool events are emitted via `EventSink::emit(...)` to SSE `/api/event` for live Center Panel updates.
   - Session messages are persisted via `LlmHostContext::with_session_store` & `save_session_store`.

## 2. Declarative JSON IR Execution (`grid_ir`)

- **LLM Sends JSON IR Only:** For structured grid operations, the LLM emits declarative JSON IR actions (`set_cell`, `set_range`, `add_row`, `remove_row`, `add_column`, `remove_column`, `resize_row`, `resize_column`, `select`, `undo`, `redo`) via the `grid_ir` JSON Schema tool.
- **Single-Authority Rust Execution:** `arunika-grid::apply_ir` validates every cell/range reference and dimension, returning `[CHECK]` errors on invalid input, and executes deterministically on `GridEngine` (64-row CoW `CellStore` + undo/redo).
- **UI Isolation:** `apps/src/components/workstation/grid/` only renders virtualized state and syncs edits with Arunika's shared tab state.
