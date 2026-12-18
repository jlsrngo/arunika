# Arunika

Arunika is an **Autonomous Document Operating System & Desktop Computer Use Agent** built with a **Pure-Rust Engine** and a native **GPUI** desktop UI (migrating from the legacy Tauri v2 + React shell; see [ARCHITECTURE.md §5](./ARCHITECTURE.md)).

All AI orchestration, tool execution, document automation (native Pure-Rust `arunika-grid`, `arunika-word`, `arunika-deck`, `arunika-pdf`, `arunika-docs`, & Native Microsoft Office COM — with strict anti-embed in-repo source ownership), and HTTP/SSE servers run in the Rust backend. The legacy TypeScript frontend (`apps/`) is a frozen **UI-only layer** with no TypeScript engine or backend.

---

## Documentation Index

| Document | Focus |
| --- | --- |
| [ARCHITECTURE.md](./ARCHITECTURE.md) | Workspace Cargo crate boundaries, dependency DAG, trait contracts, Anti-Embed / Source Ownership rule, native GPUI UI target & React/Tauri migration plan, and unrestricted terminal execution |
| [HOW-LLM.md](./HOW-LLM.md) | `agent_turn` loop, context assembly, compaction, provider routing, Local-CLI Bridge, and tool orchestration |
| [AUDIT-GUIDE.md](./AUDIT-GUIDE.md) | Crate boundary audit checklist, diff-aware CI (`gate-plan.mjs`), and guide for adding tools/providers |
| [DESIGN.md](./DESIGN.md) | Native desktop UI contract (GPUI + gpui-component — Strict Flat Edition, theme token mapping, concentric geometry, and negative constraints) |

---

## Development & Testing Commands

```bash
# Build Frontend UI (TypeScript + Vite)
npm run build -w apps

# Isolated LLM Runtime tests
cargo test -p arunika-llm-runtime

# Isolated Tool Runtime tests
cargo test -p arunika-tool-runtime

# Isolated Grid Engine & Oracle tests
cargo test -p arunika-grid

# Cross-runtime integration tests
cargo test -p arunika-engine --test runtime_integration

# Full Cargo workspace tests
cargo test --workspace
```
