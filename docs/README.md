# Arunika

Arunika is an **Autonomous Document Operating System & Desktop Computer Use Agent** built with a **Pure-Rust Engine** and a native **GPUI** desktop UI (`ui/`).

All AI orchestration, tool execution, document automation (native Pure-Rust `arunika-grid`, `arunika-word`, `arunika-deck`, `arunika-pdf`, `arunika-docs`, & Native Microsoft Office COM — with strict anti-embed in-repo source ownership), and HTTP/SSE servers run in the Rust workspace.

---

## Documentation Index

| Document | Focus |
| --- | --- |
| [ARCHITECTURE.md](./ARCHITECTURE.md) | Workspace Cargo crate boundaries, dependency DAG, trait contracts, Anti-Embed / Source Ownership rule, and unrestricted terminal execution |
| [HOW-LLM.md](./HOW-LLM.md) | `agent_turn` loop, context assembly, compaction, provider routing, Local-CLI Bridge, and tool orchestration |
| [AUDIT-GUIDE.md](./AUDIT-GUIDE.md) | Crate boundary audit checklist, diff-aware CI (`gate-plan.mjs`), and guide for adding tools/providers |
| [DESIGN.md](./DESIGN.md) | Native desktop UI contract (GPUI + gpui-component — Strict Flat Edition, theme token mapping, concentric geometry, and negative constraints) |
| [gpui-kit-ui-guidelines.md](./gpui-kit-ui-guidelines.md) | Verified `gpui-kit v1.0.0` implementation rules (backend, single `Root`, menus, focus, async, headless tests) |

---

## Development & Testing Commands

```bash
# Fast UI-only checks (no engine/tokio)
cargo test -p arunika-ui --lib --no-default-features --features no-engine

# Build native GPUI desktop binary
cargo build -p arunika-ui --bin arunika-ui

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
