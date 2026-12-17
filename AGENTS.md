# AGENTS.md

Rules for AI agents and humans working in this repository (**Windows-first: Tauri v2 + Pure-Rust Engine + React UI**). If any rule conflicts with the codebase, **stop and report**.

## 1. Core Rules (Mandatory)
1. **Strictly No Comments in Code:** **FORBIDDEN** to write comments (`//`, `/* ... */`, `///`, `//!`, `{/* ... */}`) in any application code (`apps/src/**`, `core/**`, `src-tauri/src/**`).
2. **TypeScript is UI-Only:** `apps/` is strictly for UI (React + Vite). Forbidden to place any engine, backend, or Node/TS server logic in `apps/`.
3. **No Terminal Sandbox:** Shell execution via `bash` runs directly without artificial terminal sandboxing or command restrictions. Document/file tools remain scoped to the active project folder via `contains_path` & `resolve_isolated_path`.
4. **Simple, Surgical & Evidence-Backed:** Make minimal changes and verify with real tests without dummy implementations or mocking the modified layer.
5. **Approval-Gated Docs:** Do not rewrite crate-boundary rules in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) without explicit user approval.

## 2. Execution & Testing
- Commit & push **per topic**; keep `git status --porcelain` clean.
- Isolated tests: `cargo test -p arunika-llm-runtime` | `cargo test -p arunika-tool-runtime` | `cargo test -p arunika-engine --test runtime_integration`.
- Never run two Cargo commands concurrently; use `.cargo/config.toml` (`rust-lld.exe`), avoid `--release` for dev/test.

## 3. References
- Index & Quick-Start: [`docs/README.md`](docs/README.md)
- Architecture, Crate DAG & Contracts: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- LLM Runtime & Agent Loop: [`docs/HOW-LLM.md`](docs/HOW-LLM.md)
- Audit & Diff-Aware CI: [`docs/AUDIT-GUIDE.md`](docs/AUDIT-GUIDE.md)

## 4. Closing Report
```text
Status: Complete | Partially Complete | Blocked
Changed: <1–2 sentences>
Verified: <command -> result>
Not verified: <what + reason> | none
Out-of-scope findings: <if any>
```
