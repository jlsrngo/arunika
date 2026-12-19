<div align="center">

  <img src="ArunikaLogo.svg" alt="Arunika Logo" width="96" height="96" />

  # arunika

  **Autonomous Document Operating System & Native Desktop AI Workstation**

  *Pure-Rust GPUI desktop workstation for spreadsheets, Word documents, slide decks, PDF pipelines, financial ledgers, and operational SOPs — running 100% locally with in-process Rust engines.*

  <br />

  [![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(64--bit)-111113?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/jlsrngo/arunika)
  [![UI](https://img.shields.io/badge/UI-Pure--Rust%20GPUI-cf6613?style=for-the-badge&logo=rust&logoColor=white)](ui/Cargo.toml)
  [![Engine](https://img.shields.io/badge/Engine-Pure%20Rust%20%7C%20Tokio%20%26%20Axum-111113?style=for-the-badge&logo=rust&logoColor=white)](core/arunika-engine/Cargo.toml)
  [![License: GPL v3](https://img.shields.io/badge/License-GPLv3-111113.svg?style=for-the-badge&logo=gnu&logoColor=white)](LICENSE)

  <br />

  [Website](https://juliosiringoringo.space/en/arunika) •
  [Architecture](docs/ARCHITECTURE.md) •
  [Design System](docs/DESIGN.md) •
  [LLM Runtime](docs/HOW-LLM.md) •
  [Audit Guide](docs/AUDIT-GUIDE.md)

</div>

---

## Core Capabilities

- **Native Pure-Rust GPUI Workstation (`ui/`):** Zero WebView, zero Node/TypeScript runtime — built on GPUI + `gpui-component` with a strict-flat Light & Dark theme (`#cf6613` accent) calling `arunika-engine` directly in-process.
- **Pure-Rust Document Suite (`core/`):**
  - **`arunika-grid`** — `.xlsx` / `.csv` engine with CoW cell store, undo/redo, and formula evaluation.
  - **`arunika-word`** — `.docx`, ODT, RTF, and LaTeX document engine.
  - **`arunika-deck` + `arunika-krilla`** — `.pptx` presentation engine, charts, SmartArt, and native vector PDF export.
  - **`arunika-pdf`** — PDF parser, writer, merge, and extraction.
  - **`arunika-docs`** — Native Win32 Microsoft Office COM automation & document extraction.
- **Separated Agent Runtimes:**
  - **`arunika-llm-runtime`** — `agent_turn` loop, compaction, doom-loop protection, memory, OAuth/credential store, providers, and Local-CLI Bridge (`:20188`).
  - **`arunika-tool-runtime`** — Tool registry, JSON repair, output truncation, workspace-isolated file/doc tools, SOP playbooks, 3-way reconciliation, and unrestricted `bash` execution.
- **Workspace Isolation:** File and document tools are strictly scoped to the active project folder via `contains_path` and `resolve_isolated_path`.

---

## Workspace Structure

```text
arunika/
├── ui/                         # Pure-Rust GPUI desktop app (arunika-ui)
├── core/
│   ├── arunika-contracts/      # Shared traits (EventSink, ToolExecutor, ToolHost, LlmHostContext) & paths
│   ├── arunika-llm-runtime/    # Agent loop, compaction, providers, bridge, cred_store
│   ├── arunika-tool-runtime/   # Tool registry, schemas, dispatch, and domain tools
│   ├── arunika-engine/         # Host adapters, session store, workspace, knowledge, Axum server
│   ├── arunika-grid/           # Pure-Rust spreadsheet engine
│   ├── arunika-word/           # Pure-Rust Word document engine
│   ├── arunika-deck/           # Pure-Rust presentation & PDF export engine
│   ├── arunika-krilla/         # In-repo Pure-Rust PDF vector graphics & typography engine
│   ├── arunika-pdf/            # Pure-Rust PDF parser & writer
│   ├── arunika-docs/           # Document parser & Win32 Office COM sidecar
│   └── arunika-doc-routes/     # HTTP document routes
└── docs/                       # Architecture, Design, LLM, and Audit guides
```

---

## Quick Start

```bash
# Run the native GPUI desktop workstation
cargo run -p arunika-ui

# Build the desktop binary
cargo build -p arunika-ui --bin arunika-ui

# Run changed-only tests (diff-aware)
npm run test:changed

# Run isolated crate tests
cargo test -p arunika-ui
cargo test -p arunika-llm-runtime
cargo test -p arunika-tool-runtime
cargo test -p arunika-deck
```

---

## License

Licensed under the [GNU General Public License v3.0 or later](LICENSE).
