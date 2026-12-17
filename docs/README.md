# Arunika

Arunika adalah **Autonomous Document Operating System & Desktop Computer Use Agent** berbasis **Tauri v2 + Pure-Rust Engine**.

Seluruh logika AI, eksekusi tool, automasi dokumen (ArtCraft 4-suite & Native Microsoft Office COM), dan HTTP/SSE server berjalan di backend Rust. Frontend TypeScript (`apps/`) murni berfungsi sebagai **UI Layer** tanpa engine atau backend TypeScript.

---

## Dokumentasi Utama

| Dokumen | Fokus |
| --- | --- |
| [ARCHITECTURE.md](./ARCHITECTURE.md) | Batas 5 crate Cargo, DAG dependensi, kontrak trait, prinsip TS UI-only, dan eksekusi terminal |
| [HOW-LLM.md](./HOW-LLM.md) | Siklus `agent_turn`, context assembly, compaction, provider routing, Local-CLI Bridge, dan tool orchestration |
| [AUDIT-GUIDE.md](./AUDIT-GUIDE.md) | Checklist audit crate, diff-aware CI (`gate-plan.mjs`), panduan menambah tool/provider, dan standar UI |

---

## Perintah Pengembangan & Pengujian

```bash
# Build Frontend UI (TypeScript + Vite)
npm run build -w apps

# Test terisolasi LLM Runtime
cargo test -p arunaki-llm-runtime

# Test terisolasi Tool Runtime
cargo test -p arunaki-tool-runtime

# Test integrasi lintas-runtime
cargo test -p arunaki-engine --test runtime_integration

# Test seluruh Cargo workspace
cargo test --workspace
```
