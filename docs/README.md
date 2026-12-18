# Arunika

Arunika is an **Autonomous Document Operating System & Desktop Computer Use Agent** built with **Tauri v2 + Pure-Rust Engine**.

All AI orchestration, tool execution, document automation (ArtCraft 4-suite & Native Microsoft Office COM), and HTTP/SSE servers run in the Rust backend. The TypeScript frontend (`apps/`) is strictly a **UI-only layer** with no TypeScript engine or backend.

---

## Documentation Index

| Document | Focus |
| --- | --- |
| [ARCHITECTURE.md](./ARCHITECTURE.md) | 5-crate Cargo boundaries, dependency DAG, trait contracts, TS UI-only rule, and unrestricted terminal execution |
| [HOW-LLM.md](./HOW-LLM.md) | `agent_turn` loop, context assembly, compaction, provider routing, Local-CLI Bridge, and tool orchestration |
| [AUDIT-GUIDE.md](./AUDIT-GUIDE.md) | Crate boundary audit checklist, diff-aware CI (`gate-plan.mjs`), and guide for adding tools/providers |
| [opencode-reference.md](./opencode-reference.md) | Referensi tag `opencode` acuan, verifikasi F1–F8, dan perbedaan yang disengaja |
| [opencode-v1.19.6-gap-report.md](./opencode-v1.19.6-gap-report.md) | Inventaris status fitur `opencode` `v1.19.6` vs backend Rust Arunika |
| [opencode-v2.6.0-delta-report.md](./opencode-v2.6.0-delta-report.md) | Delta arsitektur `opencode` `v2.6.0` dan status keselarasan Arunika |

---

## Development & Testing Commands

```bash
# Build Frontend UI (TypeScript + Vite)
npm run build -w apps

# Isolated LLM Runtime tests
cargo test -p arunika-llm-runtime

# Isolated Tool Runtime tests
cargo test -p arunika-tool-runtime

# Cross-runtime integration tests
cargo test -p arunika-engine --test runtime_integration

# Full Cargo workspace tests
cargo test --workspace
```
