# Audit & Verification Guide

## 1. Crate Boundary Checklist

- [ ] `core/arunika-llm-runtime/Cargo.toml` has zero dependencies on `arunika-tool-runtime`, `arunika-engine`, or `arunika-docs`.
- [ ] `core/arunika-tool-runtime/Cargo.toml` has zero dependencies on `arunika-llm-runtime` or `arunika-engine`.
- [ ] Zero backend/engine code in `apps/` (TypeScript is UI-only).
- [ ] Cross-crate communication uses only `core/arunika-contracts` traits.
- [ ] Cross-runtime integration tests live in `core/arunika-engine/tests/runtime_integration.rs`.

---

## 2. Diff-Aware CI (`scripts/gate-plan.mjs`)

CI (`.github/workflows/ci.yml`) uses `scripts/gate-plan.mjs` to test only affected crates:

- Changes in `core/arunika-llm-runtime/**` → runs `cargo test -p arunika-llm-runtime`.
- Changes in `core/arunika-tool-runtime/**` → runs `cargo test -p arunika-tool-runtime`.
- Changes in `core/arunika-docs/**` → runs `cargo test -p arunika-docs -p arunika-tool-runtime` + `runtime_integration`.
- Changes in `core/arunika-grid/**` → runs `cargo test -p arunika-grid`.
- Changes in `core/arunika-contracts/**`, `core/arunika-engine/**`, `src-tauri/**`, or `Cargo.*` → runs `cargo test --workspace`.
- Changes in `apps/**` → runs `npm run build -w apps`.

---

## 3. Adding New Capabilities

- **Adding a Tool**: Add the module under `core/arunika-tool-runtime/src/`, register it in `build_tool_definitions()` and `execute_tool_call()`. Use `&dyn ToolHost` for host services (SSE, file tracking, messaging, question).
- **Adding a Provider / Bridge**: Add the adapter under `core/arunika-llm-runtime/src/bridge/` or `provider/` without touching `arunika-tool-runtime`.
- **Adding HTTP Endpoints / UI**: Add Axum routes in `core/arunika-engine/src/` and React components in `apps/src/`.
