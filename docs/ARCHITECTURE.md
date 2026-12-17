# Arsitektur Arunika

## 1. Prinsip Dasar

1. **TypeScript Hanya UI (`apps/`)**: Tidak ada engine, backend, atau sidecar Node.js/TypeScript. Frontend React + Vite hanya bertugas merender UI, mengelola state tampilan, dan berkomunikasi dengan backend Rust (`127.0.0.1:4096` atau Tauri IPC).
2. **Pure-Rust Core & Runtime Terpisah**: Logika LLM dan eksekusi tool dipisahkan ke dua library crate independen (`arunaki-llm-runtime` dan `arunaki-tool-runtime`) di dalam Cargo workspace yang sama.
3. **Tanpa Sandbox / Batasan Terminal**: Eksekusi perintah shell melalui tool `bash` berjalan langsung tanpa lapisan sandbox atau pembatasan terminal buatan, sehingga agent dapat menjalankan utilitas sistem maupun skrip pendukung secara penuh.

---

## 2. Struktur Cargo Workspace

| Crate | Lokasi | Tanggung Jawab |
| --- | --- | --- |
| `arunaki-contracts` | `core/arunaki-contracts` | Kontrak trait publik (`EventSink`, `ToolExecutor`, `ToolHost`, `LlmHostContext`), `SessionStoreData`, dan utilitas `paths` (`contains_path`, `gen_id`, `now_ms`, `urlencoding_decode`). Zero Axum/Reqwest/Tauri. |
| `arunaki-docs` | `core/arunaki-docs` | Parser dokumen native (`.xlsx`, `.docx`, `.pptx`, `.pdf`) & automasi Win32 Office COM. |
| `arunaki-tool-runtime` | `core/arunaki-tool-runtime` | Tool registry (`build_tool_definitions`), dispatch (`execute_tool_call`), `ToolRuntime` (`ToolExecutor`), `json_repair`, `truncator`, dan seluruh implementasi domain tool (`read`, `write`, `edit`, `glob`, `grep`, `bash`, `doc_read`, `doc_com`, `image_ocr`, `open_app`, `sop`, `reconcile`, `synthesize`, `governance`, `tasks`, `telegram`, `todo`, `question`, `websearch`, `zen`). |
| `arunaki-llm-runtime` | `core/arunaki-llm-runtime` | `agent_turn` loop, `compaction`, `doom_loop`, `title`, `prompt`, `memory`, `provider` adapters & catalog, `bridge` (Local-CLI HTTP Bridge `:20188`), dan `cred_store`. |
| `arunaki-engine` | `core/arunaki-engine` | Application Host: Axum HTTP/SSE server (`:4096`), session persistence (`sessions-store.json`), `files`, `knowledge`, `desktop`, `messaging`, `network`, `permission`, `question`, `tasks`, `watcher`, serta adapter `EngineToolHost` & `EngineLlmHost`. |
| `arunaki-desktop` | `src-tauri` | Shell desktop native Tauri v2 + WebView2 yang menjalankan `arunaki-engine` di background dan mengekspor command OS/Office native. |

---

## 3. Dependency Graph (Strict Acyclic DAG)

```text
src-tauri (arunaki-desktop)
  ├── core/arunaki-engine
  └── core/arunaki-docs

core/arunaki-engine (Host & Adapters)
  ├── core/arunaki-llm-runtime
  ├── core/arunaki-tool-runtime
  ├── core/arunaki-docs
  └── core/arunaki-contracts

core/arunaki-llm-runtime
  └── core/arunaki-contracts

core/arunaki-tool-runtime
  ├── core/arunaki-contracts
  └── core/arunaki-docs
```

**Aturan Keras:**
- `arunaki-llm-runtime` **tidak boleh** bergantung pada `arunaki-tool-runtime`, `arunaki-engine`, atau `arunaki-docs`.
- `arunaki-tool-runtime` **tidak boleh** bergantung pada `arunaki-llm-runtime` atau `arunaki-engine`.
- Komunikasi antar-runtime hanya terjadi melalui kontrak trait di `arunaki-contracts` yang di-wire oleh `arunaki-engine/src/host.rs`.

---

## 4. Kontrak Trait Publik (`arunaki-contracts`)

- **`EventSink`**: Abstraksi publish event real-time (`emit(&self, directory, event_type, properties)`) ke SSE bus Engine (`broadcast::Sender<Value>`).
- **`ToolExecutor`**: Antarmuka yang dipakai `arunaki-llm-runtime` untuk membaca definisi tool (`tool_definitions`), memperbaiki argumen JSON (`repair_tool_args`), membatasi ukuran output (`bound_output`), dan mengeksekusi tool (`execute`).
- **`ToolHost`**: Layanan host yang dibutuhkan `arunaki-tool-runtime` (`event_sink`, `capture_baseline_before_write`, `record_document_change`, `validate_cell_updates`, `collect_files_recursive`, `ask_question`, `read_messaging_config`, `write_messaging_config`).
- **`LlmHostContext`**: Layanan host yang dibutuhkan `arunaki-llm-runtime` (`event_sink`, `active_knowledge`, `workspace_documents_block`, `run_native_ocr`, `open_loopback_ports`, `collect_files_recursive`, `active_workspace_root`, serta operasi `SessionStoreData`).
