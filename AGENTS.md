# AGENTS.md

Rules for AI agents and humans working in this repository (**Windows-first: Pure-Rust Engine + native GPUI UI**, migrating from legacy Tauri v2 + React). If any rule conflicts with the codebase, **stop and report**.

## 1. Core Rules (Mandatory)
1. **Strictly No Comments in Code:** **FORBIDDEN** to write comments (`//`, `/* ... */`, `///`, `//!`, `{/* ... */}`) in any application code (`apps/src/**`, `core/**`, `src-tauri/src/**`).
2. **Rust UI, Frozen React:** New UI goes to `core/arunika-ui` (GPUI + gpui-component, per [`docs/DESIGN.md`](docs/DESIGN.md)). `apps/` (React + Vite) is legacy: bug fixes only, and never any engine, backend, or Node/TS server logic.
3. **No Terminal Sandbox:** Shell execution via `bash` runs directly without artificial terminal sandboxing or command restrictions. Document/file tools remain scoped to the active project folder via `contains_path` & `resolve_isolated_path`.
4. **Simple, Surgical & Evidence-Backed:** Make minimal changes and verify with real tests without dummy implementations or mocking the modified layer.
5. **Approval-Gated Docs:** Do not rewrite crate-boundary rules in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) without explicit user approval.
6. **Anti-Embed & Source Ownership:** Forbidden to embed third-party prebuilt web apps/WASM/iframes (`apps/public/**`) or opaque black-box engines for document/PDF capabilities. Take and own Pure-Rust source code directly inside `core/` workspace crates (preserving upstream license notices when porting external crates like Krilla), following [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) & [`docs/AUDIT-GUIDE.md`](docs/AUDIT-GUIDE.md).

## 2. Execution & Testing (Batch -> Test -> Push)
- **Small Batches Only:** Work in small, focused batches (1–2 topics max). For every batch: **implement -> test changed crates/UI -> commit & push** before starting the next batch.
- **Changed-Only Testing (Mandatory):** Run `npm run test:changed` (uses `scripts/fast-gate.mjs` + `scripts/gate-plan.mjs`) so only affected crates/UI are tested instead of running full `cargo test --workspace` on every edit:
  - `core/arunika-llm-runtime/**` → `cargo test -p arunika-llm-runtime`
  - `core/arunika-tool-runtime/**` → `cargo test -p arunika-tool-runtime`
  - `core/arunika-contracts/**` or `core/arunika-engine/**` → `cargo test -p arunika-engine --test runtime_integration` + `cargo test --workspace`
  - `apps/**` → `npm run build -w apps`
- Keep `git status --porcelain` clean after every batch push.
- Never run two Cargo commands concurrently; use `.cargo/config.toml` (`rust-lld.exe`), avoid `--release` for dev/test.

## 3. References
- Index & Quick-Start: [`docs/README.md`](docs/README.md)
- Architecture, Crate DAG & Contracts: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- LLM Runtime & Agent Loop: [`docs/HOW-LLM.md`](docs/HOW-LLM.md)
- Audit & Diff-Aware CI: [`docs/AUDIT-GUIDE.md`](docs/AUDIT-GUIDE.md)
- Desktop UI System (GPUI, Strict Flat): [`docs/DESIGN.md`](docs/DESIGN.md)

## 4. Closing Report
```text
Status: Complete | Partially Complete | Blocked
Changed: <1–2 sentences>
Verified: <command -> result>
Not verified: <what + reason> | none
Out-of-scope findings: <if any>
```
