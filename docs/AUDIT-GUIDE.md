# Panduan Audit & Verifikasi

## 1. Checklist Audit Batas Crate

- [ ] `core/arunaki-llm-runtime/Cargo.toml` tidak memiliki dependency ke `arunaki-tool-runtime`, `arunaki-engine`, atau `arunaki-docs`.
- [ ] `core/arunaki-tool-runtime/Cargo.toml` tidak memiliki dependency ke `arunaki-llm-runtime` atau `arunaki-engine`.
- [ ] Tidak ada kode backend/engine di `apps/` (TypeScript murni UI).
- [ ] Komunikasi lintas-crate hanya lewat trait di `core/arunaki-contracts`.
- [ ] Test integrasi lintas-runtime berada di `core/arunaki-engine/tests/runtime_integration.rs`.

---

## 2. Diff-Aware CI (`scripts/gate-plan.mjs`)

CI (`.github/workflows/ci.yml`) menggunakan `scripts/gate-plan.mjs` untuk menguji crate yang terdampak saja:

- Perubahan di `core/arunaki-llm-runtime/**` → hanya menjalankan `cargo test -p arunaki-llm-runtime`.
- Perubahan di `core/arunaki-tool-runtime/**` → hanya menjalankan `cargo test -p arunaki-tool-runtime`.
- Perubahan di `core/arunaki-docs/**` → menjalankan `cargo test -p arunaki-docs -p arunaki-tool-runtime` + `runtime_integration`.
- Perubahan di `core/arunaki-contracts/**`, `core/arunaki-engine/**`, `src-tauri/**`, atau `Cargo.*` → menjalankan `cargo test --workspace`.
- Perubahan di `apps/**` → menjalankan `bun run build` di `apps/`.

---

## 3. Panduan Menambah Fitur Baru

- **Menambah Tool Baru**: Tambahkan modul di `core/arunaki-tool-runtime/src/`, daftarkan definisi di `build_tool_definitions()` dan dispatch di `execute_tool_call()`. Jika butuh akses host (SSE, file tracking, messaging, question), gunakan `&dyn ToolHost`.
- **Menambah Provider / Bridge Baru**: Tambahkan adapter di `core/arunaki-llm-runtime/src/bridge/` atau `provider/` tanpa menyentuh `arunaki-tool-runtime`.
- **Menambah Endpoint HTTP / UI**: Tambahkan route Axum di `core/arunaki-engine/src/` dan komponen React di `apps/src/`.
