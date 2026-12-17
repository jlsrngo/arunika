# AGENTS.md

Rules for AI agents and humans working in this repository (**Windows-first: Tauri v2 + Pure-Rust Engine + React UI**). If any rule conflicts with the codebase, **stop and report**.

## 1. Core Rules (Mandatory)
1. **Strictly No Comments in Code:** **DILARANG KERAS** menulis komentar (`//`, `/* ... */`, `///`, `//!`, `{/* ... */}`) di seluruh kode aplikasi (`apps/src/**`, `core/**`, `src-tauri/src/**`).
2. **TypeScript is UI-Only:** `apps/` hanya untuk UI (React + Vite). Dilarang menaruh engine, backend, atau logika server Node/TS di `apps/`.
3. **No Terminal Sandbox:** Eksekusi shell via `bash` berjalan langsung tanpa sandbox/pembatasan terminal. Isolasi path dokumen (`contains_path` / `resolve_isolated_path`) tetap berlaku untuk tool file/dokumen.
4. **Simple, Surgical & Evidence-Backed:** Ubah seperlunya, verifikasi dengan test nyata tanpa dummy/mocking layer yang diubah.
5. **Approval-Gated Docs:** Jangan ubah aturan batas crate di [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) tanpa persetujuan user.

## 2. Execution & Testing
- Commit & push **per topik**; jaga `git status --porcelain` bersih.
- Test terisolasi: `cargo test -p arunaki-llm-runtime` | `cargo test -p arunaki-tool-runtime` | `cargo test -p arunaki-engine --test runtime_integration`.
- Jangan jalankan dua perintah Cargo bersamaan; gunakan `.cargo/config.toml` (`rust-lld.exe`), hindari `--release` untuk dev/test.

## 3. References
- Indeks & Quick-Start: [`docs/README.md`](docs/README.md)
- Arsitektur, Crate DAG & Kontrak: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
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
