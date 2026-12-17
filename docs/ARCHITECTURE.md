# Arunika Architecture

## 1. Core Principles

1. **TypeScript is UI-Only (`apps/`):** There is no TypeScript/Node.js engine, backend, or sidecar. The React + Vite frontend only renders UI, manages view state, and communicates with the Rust backend (`127.0.0.1:4096` or Tauri IPC).
2. **Pure-Rust Core & Separated Runtimes:** LLM orchestration and tool execution are separated into two independent library crates (`arunaki-llm-runtime` and `arunaki-tool-runtime`) within the same Cargo workspace.
3. **No Terminal Sandbox / Restrictions:** Shell execution via the `bash` tool runs directly without artificial terminal sandboxing or command restrictions, enabling full system and script execution.

---

## 2. Cargo Workspace Layout

| Crate | Path | Responsibilities |
| --- | --- | --- |
| `arunaki-contracts` | `core/arunaki-contracts` | Public trait contracts (`EventSink`, `ToolExecutor`, `ToolHost`, `LlmHostContext`), `SessionStoreData`, and `paths` (`contains_path`, `gen_id`, `now_ms`, `urlencoding_decode`). Zero Axum/Reqwest/Tauri. |
| `arunaki-docs` | `core/arunaki-docs` | Native document parser (`.xlsx`, `.docx`, `.pptx`, `.pdf`) & Win32 Office COM automation. |
| `arunaki-tool-runtime` | `core/arunaki-tool-runtime` | Tool registry (`build_tool_definitions`), dispatch (`execute_tool_call`), `ToolRuntime` (`ToolExecutor`), `json_repair`, `truncator`, and all domain tool implementations (`read`, `write`, `edit`, `glob`, `grep`, `bash`, `doc_read`, `doc_com`, `image_ocr`, `open_app`, `sop`, `reconcile`, `synthesize`, `governance`, `tasks`, `telegram`, `todo`, `question`, `websearch`, `zen`). |
| `arunaki-llm-runtime` | `core/arunaki-llm-runtime` | `agent_turn` loop, `compaction`, `doom_loop`, `title`, `prompt`, `memory`, `provider` adapters & catalog, `bridge` (Local-CLI HTTP Bridge `:20188`), and `cred_store`. |
| `arunaki-engine` | `core/arunaki-engine` | Application Host: Axum HTTP/SSE server (`:4096`), session persistence (`sessions-store.json`), `files`, `knowledge`, `desktop`, `messaging`, `network`, `permission`, `question`, `tasks`, `watcher`, and `EngineToolHost` / `EngineLlmHost` adapters. |
| `arunaki-desktop` | `src-tauri` | Native Tauri v2 + WebView2 desktop shell hosting `arunaki-engine` and exposing native OS/Office commands. |

---

## 3. Dependency Graph (Strict Acyclic DAG)

```text
src-tauri (arunaki-desktop)
  ├── core/arunaki-engine
  └── core/arunaki-docs

core/arunaki-engine (Host & Adapters)
  ├── core/arunaki-llm-runtime
  ├── core/arunaki-tool-runtime
  ├── core/arunaki-docs
  └── core/arunaki-contracts

core/arunaki-llm-runtime
  └── core/arunaki-contracts

core/arunaki-tool-runtime
  ├── core/arunaki-contracts
  └── core/arunaki-docs
```

**Hard Invariants:**
- `arunaki-llm-runtime` **must never** depend on `arunaki-tool-runtime`, `arunaki-engine`, or `arunaki-docs`.
- `arunaki-tool-runtime` **must never** depend on `arunaki-llm-runtime` or `arunaki-engine`.
- Cross-runtime communication occurs exclusively through `arunaki-contracts` traits wired by `arunaki-engine/src/host.rs`.

---

## 4. Public Trait Contracts (`arunaki-contracts`)

- **`EventSink`**: Real-time event publishing abstraction (`emit(&self, directory, event_type, properties)`) into the Engine SSE bus (`broadcast::Sender<Value>`).
- **`ToolExecutor`**: Interface used by `arunaki-llm-runtime` to fetch tool schemas (`tool_definitions`), repair JSON arguments (`repair_tool_args`), bound output size (`bound_output`), and execute tools (`execute`).
- **`ToolHost`**: Host services required by `arunaki-tool-runtime` (`event_sink`, `capture_baseline_before_write`, `record_document_change`, `validate_cell_updates`, `collect_files_recursive`, `ask_question`, `read_messaging_config`, `write_messaging_config`).
- **`LlmHostContext`**: Host services required by `arunaki-llm-runtime` (`event_sink`, `active_knowledge`, `workspace_documents_block`, `run_native_ocr`, `open_loopback_ports`, `collect_files_recursive`, `active_workspace_root`, and `SessionStoreData` persistence).
