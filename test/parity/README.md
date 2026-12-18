# Parity harness (OpenCode ↔ Arunika)

Menjalankan `arunika-engine` terhadap provider palsu yang skripnya deterministik, lalu mencocokkan perilakunya pada **58 skenario** (`K01`–`K58`, didefinisikan di `scripts/parity/lib/scenarios-w1-w5.mjs` dan `scripts/parity/lib/scenarios-w6-w12.mjs`).

## Perintah

```bash
node scripts/parity/self-test.mjs                                      # uji harness sendiri, tanpa engine
node scripts/parity/run-conformance.mjs                                # spawn engine terisolasi (spec-derived oracle, 58 skenario)
node scripts/parity/run-conformance.mjs --only K01,K08                 # jalankan subset skenario
node scripts/parity/run-conformance.mjs --engine http://127.0.0.1:4196 # attach ke engine aktif
node scripts/parity/record-golden.mjs                                  # rekam ulang OpenCode oracle ke golden/
node scripts/parity/run-conformance.mjs --golden scripts/parity/golden # exact conformance terhadap rekaman OpenCode
```

Mode default memakai `scripts/parity/live-stack.mjs`: `HOME` sementara, `arunika.json` terisolasi yang menunjuk ke `fake-provider.mjs`, dan `arunika-engine` pada port sementara (tanpa menjalankan Vite). Membutuhkan binary `arunika-engine` (`cargo build -p arunika-engine --bin arunika-engine`).

Mode `--engine` memakai engine yang sudah berjalan (kredensial dari `ARUNIKA_SERVER_USERNAME`/`ARUNIKA_SERVER_PASSWORD` atau `~/.arunika/dev-server-password`); runner mencetak potongan konfigurasi provider yang harus ditambahkan ke `arunika.json`.

## Oracle Golden & Status

- Rekaman golden pada `scripts/parity/golden/` (K01–K58) direkam dari commit OpenCode yang tercatat di `scripts/parity/golden/manifest.json` (`opencodeCommit: 4f51455a5da7859e4f1a1b6abcc54b67bf7b7a4b`).
- Tanpa `--golden`, ekspektasi diturunkan dari spesifikasi (`ORACLE spec-derived`, self-check Arunika).
- Dengan `--golden scripts/parity/golden`, runner membandingkan event ternormalisasi + request provider secara exact terhadap baseline OpenCode tersebut.
- Skor = `lulus / 58`. Skenario `implemented: false` **dihitung gagal**, tidak pernah di-skip. Exit code `0` hanya bila `58/58`.

## Artefak

| Path | Isi |
|---|---|
| `report/score.txt` | label oracle + skor run terakhir |
| `report/failures.ndjson` | satu baris per tes gagal (`status`, `detail`) |
| `report/engine.log` | stdout/stderr engine selama run (mode spawn) |
| `actual/K*.ndjson` | event ternormalisasi + request provider per tes |

Folder `actual/` dan artefak `report/score.txt` / `report/failures.ndjson` bersifat sementara dan tidak di-commit.
