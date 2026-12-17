# Audit & Verification Guide

## 1. Crate Boundary Checklist

- [ ] `core/arunaki-llm-runtime/Cargo.toml` has zero dependencies on `arunaki-tool-runtime`, `arunaki-engine`, or `arunaki-docs`.
- [ ] `core/arunaki-tool-runtime/Cargo.toml` has zero dependencies on `arunaki-llm-runtime` or `arunaki-engine`.
- [ ] Zero backend/engine code in `apps/` (TypeScript is UI-only).
- [ ] Cross-crate communication uses only `core/arunaki-contracts` traits.
- [ ] Cross-runtime integration tests live in `core/arunaki-engine/tests/runtime_integration.rs`.

---

## 2. Diff-Aware CI (`scripts/gate-plan.mjs`)

CI (`.github/workflows/ci.yml`) uses `scripts/gate-plan.mjs` to test only affected crates:

- Changes in `core/arunaki-llm-runtime/**` → runs `cargo test -p arunaki-llm-runtime`.
- Changes in `core/arunaki-tool-runtime/**` → runs `cargo test -p arunaki-tool-runtime`.
- Changes in `core/arunaki-docs/**` → runs `cargo test -p arunaki-docs -p arunaki-tool-runtime` + `runtime_integration`.
- Changes in `core/arunaki-contracts/**`, `core/arunaki-engine/**`, `src-tauri/**`, or `Cargo.*` → runs `cargo test --workspace`.
- Changes in `apps/**` → runs `bun run build` in `apps/`.

---

## 3. Adding New Capabilities

- **Adding a Tool**: Add the module under `core/arunaki-tool-runtime/src/`, register it in `build_tool_definitions()` and `execute_tool_call()`. Use `&dyn ToolHost` for host services (SSE, file tracking, messaging, question).
- **Adding a Provider / Bridge**: Add the adapter under `core/arunaki-llm-runtime/src/bridge/` or `provider/` without touching `arunaki-tool-runtime`.
- **Adding HTTP Endpoints / UI**: Add Axum routes in `core/arunaki-engine/src/` and React components in `apps/src/`.
