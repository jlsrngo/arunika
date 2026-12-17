# AGENTS.md

General rules for AI agents (and humans) working in this repository (**Windows-first: Tauri v2 + Pure-Rust Engine + React UI**). If any rule conflicts with the reality in the codebase, **stop and report** — do not make silent choices and do not fabricate contents of files that do not exist.

---

## 1. General Working Principles

1. **Think first.** State assumptions. If there are multiple interpretations or mismatches with the existing setup, surface them — do not choose silently. Mention simpler solutions when available.
2. **Simple & surgical.** Write the minimum code needed to solve the problem. Touch only what is necessary. Every diff line must be traceable to the request.
3. **STRICTLY NO COMMENTS IN CODE (MANDATORY — ZERO TOLERANCE).**
   - **DILARANG KERAS menulis komentar dalam bentuk apa pun** (`//`, `/* ... */`, `///`, `//!`, `{/* ... */}`) di seluruh file kode aplikasi (`apps/src/**`, `core/**`, `src-tauri/src/**`).
   - Kode harus self-documenting melalui penamaan fungsi, tipe, dan struktur modul yang jelas.
4. **Goal-oriented & evidence-backed.** Reproduce a bug before fixing it; verify criteria through real tests (without dummy implementations or mocking the modified layer) before claiming completion.
5. **TypeScript is UI-Only (MANDATORY).** `apps/` (TypeScript + React + Vite) is strictly the UI layer. **Forbidden** to put any engine, backend, or Node.js/TypeScript server logic in `apps/`. All runtime, AI, tool, and document logic belongs in Rust crates under `core/`.
6. **No Terminal Sandbox (MANDATORY).** Shell execution via `bash` runs directly without artificial terminal sandboxing or command restrictions. Document/file tools (`read`, `write`, `edit`, `glob`, `grep`, `doc_read`, `doc_com`) remain scoped to the active project folder via `contains_path` & `resolve_isolated_path`.
7. **Architecture documents are approval-gated.** Do not rewrite crate-boundary rules in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) on your own initiative without explicit user request or approval.

---

## 2. Efficient Execution Rules (Mandatory)

1. **1 task = focused batch (1–2 topics).** Split large cross-crate tasks into sequential per-topic commits and pushes, verified individually (`cargo test -p <crate>`), rather than piling up broad changes in one big push.
2. **Isolated runtime testing:**
   - Changes in `core/arunaki-llm-runtime/**` → run `cargo test -p arunaki-llm-runtime`.
   - Changes in `core/arunaki-tool-runtime/**` → run `cargo test -p arunaki-tool-runtime`.
   - Changes to contracts (`core/arunaki-contracts/**`) or host (`core/arunaki-engine/**`) → run `cargo test -p arunaki-engine --test runtime_integration` and `cargo test --workspace`.
3. **Preflight before full gate.** Run `cargo check --workspace` before running full workspace tests so compile errors are caught early.
4. **Do not waste build/cache time:**
   - **Never run two Cargo commands concurrently** (`target/.cargo-lock`).
   - **Do not touch `Cargo.toml`** without a task-specific reason (invalidates the Rust dependency cache).
   - **Use fast dev/test profiles** (`.cargo/config.toml` with `rust-lld.exe` + `debug = 0` + `codegen-units = 256`); avoid `--release` during routine development unless explicitly requested.
5. **Source Control Hygiene:** Commit & push per topic; keep `git status --porcelain` clean at the end of a task.

---

## 3. Development Direction & References

* **Documentation index:** [`docs/README.md`](docs/README.md)
* **Architecture & Contracts:** [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/HOW-LLM.md`](docs/HOW-LLM.md), [`docs/AUDIT-GUIDE.md`](docs/AUDIT-GUIDE.md)
* **Fix-at-the-owner rule (MANDATORY):**
  - `core/arunaki-contracts`: Public trait contracts (`EventSink`, `ToolExecutor`, `ToolHost`, `LlmHostContext`), `SessionStoreData`, `paths`. Zero Axum/Reqwest/Tauri.
  - `core/arunaki-llm-runtime`: Agent loop (`agent_turn`), compaction, doom-loop, prompts, memory, providers, local-CLI bridge (`:20188`), `cred_store`. **Must never depend on `arunaki-tool-runtime`, `arunaki-engine`, or `arunaki-docs`.**
  - `core/arunaki-tool-runtime`: Tool registry, schemas, dispatch, `json_repair`, `truncator`, and all domain tool implementations. **Must never depend on `arunaki-llm-runtime` or `arunaki-engine`.**
  - `core/arunaki-docs`: Native document parser & Win32 Office COM sidecar.
  - `core/arunaki-engine`: Application Host (Axum HTTP/SSE `:4096`, session persistence, workspace/files/knowledge, messaging, desktop, and `EngineToolHost`/`EngineLlmHost` adapters).
  - `src-tauri`: Tauri v2 + WebView2 desktop shell.
  - `apps/`: React + Vite UI only. Must obey React Rules of Hooks (all hooks before early returns), zero-emoji UI standard, monochrome telemetry (no emerald status dots), and disabled native browser context menu.

---

## 4. Closing Report (Mandatory Format)

```text
Status: Complete | Partially Complete | Blocked
Changed: <1–2 sentences>
Verified: <command -> result>
Not verified: <what + reason> | none
Out-of-scope findings: <if any>
```

`Complete` may only be used when all relevant verifications pass and the request is fully satisfied.
