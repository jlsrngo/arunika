# Arunika

Arunika is an **Autonomous Document Operating System & Desktop Computer Use Agent** built with **Tauri v2 + Pure-Rust Engine**.

All AI orchestration, tool execution, document automation (PdfCraft, DeckCraft, internal `arunika-grid`, `arunika-docs`, & Native Microsoft Office COM), and HTTP/SSE servers run in the Rust backend. The TypeScript frontend (`apps/`) is strictly a **UI-only layer** with no TypeScript engine or backend.

---

## Documentation Index

| Document | Focus |
| --- | --- |
| [ARCHITECTURE.md](./ARCHITECTURE.md) | 6-crate Cargo boundaries, dependency DAG, trait contracts, TS UI-only rule, and unrestricted terminal execution |
| [HOW-LLM.md](./HOW-LLM.md) | `agent_turn` loop, context assembly, compaction, provider routing, Local-CLI Bridge, and tool orchestration |
| [AUDIT-GUIDE.md](./AUDIT-GUIDE.md) | Crate boundary audit checklist, diff-aware CI (`gate-plan.mjs`), and guide for adding tools/providers |
| [desain.md](./desain.md) | Desktop UI system contract (Tailwind CSS — Strict Flat Edition, semantic tokens, concentric geometry, and negative constraints) |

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
