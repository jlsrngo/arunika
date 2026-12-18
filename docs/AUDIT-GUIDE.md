# Audit & Verification Guide

## 1. Crate Boundary & Anti-Embed Checklist

- [ ] `core/arunika-llm-runtime/Cargo.toml` has zero dependencies on `arunika-tool-runtime`, `arunika-engine`, `arunika-docs`, or document crates (`arunika-grid`, `arunika-word`, `arunika-deck`, `arunika-pdf`).
- [ ] `core/arunika-tool-runtime/Cargo.toml` has zero dependencies on `arunika-llm-runtime` or `arunika-engine`.
- [ ] Document crates (`arunika-grid`, `arunika-word`, `arunika-deck`, `arunika-pdf`) have zero internal workspace crate dependencies.
- [ ] Zero backend/engine code in `apps/` (legacy, frozen) and zero engine/LLM/tool/document logic in `core/arunika-ui`.
- [ ] Zero WebView, HTML/CSS, or JavaScript runtime in `core/arunika-ui`; zero color literals, `shadow*`, or `linear_gradient` in `core/arunika-ui/src/**` ([`DESIGN.md`](./DESIGN.md) §6).
- [ ] **Anti-Embed:** Zero prebuilt third-party web/WASM/iframe embeds under `apps/public/` or `apps/src/`, and zero opaque external binary sidecars for document/PDF rendering.
- [ ] **In-Repo Source Ownership:** Document and PDF rendering engines (including ported/adapted Rust code such as Krilla or PDF/Word/Deck/Grid renderers) must be maintained as inspectable Pure-Rust source inside `core/` with upstream license notices preserved, rather than wrapped as black-box embeds.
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
- Changes in `apps/**` → runs `npm run build -w apps` (legacy, until cutover).
- Changes in `core/arunika-ui/**` → runs `cargo test -p arunika-ui` (rule added with the scaffold batch).

---

## 3. Adding New Capabilities

- **Adding a Tool**: Add the module under `core/arunika-tool-runtime/src/`, register it in `build_tool_definitions()` and `execute_tool_call()`. Use `&dyn ToolHost` for host services (SSE, file tracking, messaging, question).
- **Adding a Provider / Bridge**: Add the adapter under `core/arunika-llm-runtime/src/bridge/` or `provider/` without touching `arunika-tool-runtime`.
- **Adding HTTP Endpoints / UI**: Add Axum routes or in-process APIs in `core/arunika-engine/src/` and GPUI views in `core/arunika-ui/src/` (no new React screens in `apps/`).
