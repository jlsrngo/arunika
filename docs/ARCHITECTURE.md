# Arunika Architecture

## 1. Core Principles

1. **Pure-Rust Native UI (`core/arunika-ui`):** The target desktop UI is native Rust built on GPUI + gpui-component (no WebView, HTML, CSS, or JavaScript), calling `arunika-engine` in-process. The legacy React + Vite UI (`apps/`) and Tauri shell (`src-tauri`) are frozen (bug fixes only) and are deleted once every screen is ported (see §5). Until then, `apps/` stays UI-only: no TypeScript/Node.js engine, backend, or sidecar.
2. **Pure-Rust Core & Separated Runtimes:** LLM orchestration and tool execution are separated into two independent library crates (`arunika-llm-runtime` and `arunika-tool-runtime`) within the same Cargo workspace.
3. **No Terminal Sandbox / Restrictions:** Shell execution via the `bash` tool runs directly without artificial terminal sandboxing or command restrictions, enabling full system and script execution.
4. **Anti-Embed & In-Repo Source Ownership:**
   - **Forbidden (`anti-embed`):** Do not embed third-party prebuilt web apps, opaque iframe/WASM bundles (e.g., prebuilt third-party bundles under `apps/public/`), external engine binaries, or opaque runtime sidecars to supply core product capabilities.
   - **Own the Source in `core/`:** Document, spreadsheet, word-processing, presentation, and PDF capabilities—including upstream Rust engines/renderers such as Krilla or DeckCraft-derived pipelines—must be taken in as editable, auditable Pure-Rust source code inside `core/` workspace crates rather than kept as black-box embeds or untouchable opaque wrappers.
   - **Attribution & Compatibility:** When taking MIT/Apache Rust source into this `GPL-3.0-or-later` workspace, retain required upstream `LICENSE` / attribution notices in the ported crate and isolate ported code cleanly behind workspace crate boundaries.
   - **In-Repo PDF Vector Engine:** `arunika-krilla` (`core/arunika-krilla`) owns the Pure-Rust PDF graphics/text engine ported from `LaurenzV/krilla`, consumed directly by `arunika-deck` via workspace path dependency.

---

## 2. Cargo Workspace Layout

| Crate | Path | Responsibilities |
| --- | --- | --- |
| `arunika-contracts` | `core/arunika-contracts` | Public trait contracts (`EventSink`, `ToolExecutor`, `ToolHost`, `LlmHostContext`), `SessionStoreData`, and `paths` (`contains_path`, `gen_id`, `now_ms`, `urlencoding_decode`). Zero Axum/Reqwest/Tauri. |
| `arunika-docs` | `core/arunika-docs` | Native document parser (`.xlsx`, `.docx`, `.pptx`, `.pdf`) & Win32 Office COM automation. |
| `arunika-grid` | `core/arunika-grid` | Pure-Rust grid data model (`CellRef`, `RangeRef`, `GridValue`), 64-row CoW `CellStore`, `Selection`, `GridEngine` (undo/redo, `visible_window`), OOXML `.xlsx`/`.csv`, and declarative `GridIr` (`apply_ir`). Zero workspace dependencies. |
| `arunika-word` | `core/arunika-word` | Pure-Rust Word document engine, OOXML `.docx`/ODT/RTF/LaTeX I/O, and declarative `WordIr`. Zero workspace dependencies. |
| `arunika-krilla` | `core/arunika-krilla` | Pure-Rust PDF vector graphics and typography engine ported from `LaurenzV/krilla` (zero workspace dependencies). |
| `arunika-deck` | `core/arunika-deck` | Pure-Rust presentation engine, OOXML `.pptx` I/O, charts, SmartArt, PDF export via `arunika-krilla`, and declarative `DeckIr`. |
| `arunika-pdf` | `core/arunika-pdf` | Pure-Rust PDF parser/writer and declarative `PdfIr`. Zero workspace dependencies. |
| `arunika-tool-runtime` | `core/arunika-tool-runtime` | Tool registry (`build_tool_definitions`), dispatch (`execute_tool_call`), `ToolRuntime` (`ToolExecutor`), `json_repair`, `truncator`, and all domain tool implementations (`read`, `write`, `edit`, `glob`, `grep`, `bash`, `doc_read`, `doc_com`, `grid`, `image_ocr`, `open_app`, `sop`, `reconcile`, `synthesize`, `governance`, `tasks`, `telegram`, `todo`, `question`, `websearch`, `zen`). |
| `arunika-llm-runtime` | `core/arunika-llm-runtime` | `agent_turn` loop, `compaction`, `doom_loop`, `title`, `prompt`, `memory`, `provider` adapters & catalog, `bridge` (Local-CLI HTTP Bridge `:20188`), and `cred_store`. |
| `arunika-doc-routes` | `core/arunika-doc-routes` | HTTP document parsing (`/api/desktop/parse-*`), deck PDF export (`/api/desktop/export-deck-pdf`), and grid registry (`/api/grid/*`) endpoints backed by `arunika-grid`, `arunika-word`, `arunika-deck`, `arunika-pdf`, and `arunika-docs`. |
| `arunika-engine` | `core/arunika-engine` | Application Host: Axum HTTP/SSE server (`:4096`), session persistence (`sessions-store.json`), `files`, `knowledge`, `desktop`, `messaging`, `network`, `permission`, `question`, `tasks`, `watcher`, and `EngineToolHost` / `EngineLlmHost` adapters; mounts `arunika-doc-routes` via default `doc-routes` feature (no GUI/WebView shell or direct document crate coupling). |
| `arunika-webview` | `core/arunika-webview` | Legacy native Windows WebView2 (`tao`/`wry`) desktop launcher hosting `arunika-engine`. Separated from `arunika-engine` so engine/runtime builds do not compile or link desktop WebView dependencies. |
| `arunika-ui` *(planned)* | `core/arunika-ui` | Native GPUI + gpui-component desktop app (`arunika.exe`): window, title bar, dock layout, views, theme (`themes/arunika.json`). Calls `arunika-engine` Rust APIs in-process. Follows [`DESIGN.md`](./DESIGN.md). |
| `arunika-desktop` *(legacy)* | `src-tauri` | Tauri v2 + WebView2 shell hosting `arunika-engine` and native OS/Office commands. Frozen; replaced by `arunika-ui`. |

---

## 3. Dependency Graph (Strict Acyclic DAG)

```text
core/arunika-ui (planned, replaces src-tauri)
  ├── core/arunika-engine
  └── core/arunika-docs

core/arunika-webview (legacy WebView2 launcher)
  └── core/arunika-engine

src-tauri (arunika-desktop, legacy)
  ├── core/arunika-engine
  └── core/arunika-docs

core/arunika-engine (Host & Adapters)
  ├── core/arunika-llm-runtime
  ├── core/arunika-tool-runtime
  ├── core/arunika-doc-routes (optional default feature)
  ├── core/arunika-docs
  └── core/arunika-contracts

core/arunika-doc-routes
  ├── core/arunika-contracts
  ├── core/arunika-docs
  ├── core/arunika-grid
  ├── core/arunika-word
  ├── core/arunika-deck
  └── core/arunika-pdf

core/arunika-llm-runtime
  └── core/arunika-contracts

core/arunika-tool-runtime
  ├── core/arunika-contracts
  ├── core/arunika-docs
  ├── core/arunika-grid
  ├── core/arunika-word
  ├── core/arunika-deck
  └── core/arunika-pdf
```

**Hard Invariants:**
- `arunika-llm-runtime` **must never** depend on `arunika-tool-runtime`, `arunika-engine`, `arunika-docs`, or document crates (`arunika-grid`, `arunika-word`, `arunika-deck`, `arunika-pdf`).
- `arunika-tool-runtime` **must never** depend on `arunika-llm-runtime` or `arunika-engine`.
- `arunika-grid`, `arunika-word`, `arunika-deck`, and `arunika-pdf` **must never** depend on any other workspace crate.
- Cross-runtime communication occurs exclusively through `arunika-contracts` traits wired by `arunika-engine/src/host.rs`.
- No crate may depend on `arunika-ui`; it is a leaf application crate. `arunika-ui` must not contain engine, LLM, tool, or document logic; it only renders and dispatches to `arunika-engine`.

---

## 4. Public Trait Contracts (`arunika-contracts`)

- **`EventSink`**: Real-time event publishing abstraction (`emit(&self, directory, event_type, properties)`) into the Engine SSE bus (`broadcast::Sender<Value>`).
- **`ToolExecutor`**: Interface used by `arunika-llm-runtime` to fetch tool schemas (`tool_definitions`), repair JSON arguments (`repair_tool_args`), bound output size (`bound_output`), and execute tools (`execute`).
- **`ToolHost`**: Host services required by `arunika-tool-runtime` (`event_sink`, `capture_baseline_before_write`, `record_document_change`, `validate_cell_updates`, `collect_files_recursive`, `ask_question`, `read_messaging_config`, `write_messaging_config`).
- **`LlmHostContext`**: Host services required by `arunika-llm-runtime` (`event_sink`, `active_knowledge`, `workspace_documents_block`, `run_native_ocr`, `open_loopback_ports`, `collect_files_recursive`, `active_workspace_root`, and `SessionStoreData` persistence).

---

## 5. UI Migration Plan (React/Tauri → GPUI)

Each step is one small batch (implement → test → commit & push).

1. **Docs:** Update `ARCHITECTURE.md`, `DESIGN.md`, `AUDIT-GUIDE.md`, `AGENTS.md`, `README.md` for the GPUI target. *(this batch)*
2. **Scaffold:** Add `core/arunika-ui` (depends on `gpui-kit`, `arunika-engine`), `themes/arunika.json` (light + dark, `shadow: false`, accent from current `#cf6613`), an empty window with `TitleBar` + `DockArea`, and a gate-plan rule `core/arunika-ui/**` → `cargo test -p arunika-ui`.
3. **Engine in-process API:** Expose the session/chat/files/settings operations the UI needs as plain Rust APIs (plus an event `broadcast::Receiver`) from `arunika-engine`, so the UI never goes through `127.0.0.1:4096`.
4. **Port screens, one per batch:** shell layout → left explorer → chat panel → center tabs/editor → settings → knowledge → grid → word/deck/pdf viewers → SOP screens.
5. **Cutover:** Make `arunika-ui` the shipped `arunika.exe`, then delete `apps/`, `src-tauri/`, Node tooling, and the `apps/**` gate rule. Keep the Axum server only if external clients (Local-CLI bridge, messaging) still need it.

Until step 5, `apps/` and `src-tauri/` receive bug fixes only; new UI work goes to `core/arunika-ui`.
