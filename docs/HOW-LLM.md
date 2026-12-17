# Cara Kerja LLM Runtime (`arunaki-llm-runtime`)

## 1. Siklus `agent_turn`

1. **Inisialisasi Host & Tools**: `arunaki-engine::ensure_runtime_registered()` mendaftarkan `EngineLlmHost` dan `ToolRuntime` ke `arunaki_llm_runtime::register_runtime(...)`.
2. **Context Assembly**:
   - Menyuntikkan blok `<env>` (folder aktif, OS, tanggal, hari, jam lokal).
   - Mengambil daftar dokumen workspace via `LlmHostContext::workspace_documents_block`.
   - Memuat living memory (`.arunaki/ARUNAKI.md`) dari `arunaki::memory`.
   - Memuat knowledge aktif via `LlmHostContext::active_knowledge`.
   - Jika ada attachment gambar, mengekstrak teks melalui `LlmHostContext::run_native_ocr`.
3. **Compaction & Context Budget**:
   - Sebelum mengirim request ke model, `session::compaction` memeriksa panjang riwayat chat.
   - Jika mendekati batas token atau terjadi context overflow error, `emergency_compact_messages` meringkas riwayat secara otomatis.
4. **Provider Routing & Local-CLI Bridge**:
   - `provider::config` membaca konfigurasi provider aktif dan `cred_store` melakukan harvesting/refresh token OAuth.
   - Request diarahkan ke provider cloud langsung atau ke Local-CLI Bridge (`127.0.0.1:20188` pada `bridge/`) untuk adapter `antigravity`, `claude`, `codex`, dan `kiro`.
5. **Tool-Call Orchestration**:
   - `agent_turn` mengambil daftar schema dari `ToolExecutor::tool_definitions()`.
   - Setiap tool call dari model melewati `ToolExecutor::repair_tool_args()`, dicek oleh `DoomLoopDetector`, lalu dieksekusi via `ToolExecutor::execute()`.
   - Hasil tool dibatasi ukurannya menggunakan `ToolExecutor::bound_output()` sebelum dimasukkan kembali ke `chat_messages`.
6. **Event Streaming & Persistence**:
   - Seluruh progres token, status thinking, dan hasil tool dipancarkan lewat `EventSink::emit(...)` ke SSE `/api/event` sehingga UI Panel Tengah ter-update secara real-time.
   - Pesan sesi disimpan melalui `LlmHostContext::with_session_store` & `save_session_store`.
