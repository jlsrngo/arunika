# Arunika Oracle & E2E Test Suite

This directory organizes **Oracle** and **E2E** test runners by domain subfolder so every parity and integration claim can be independently reproduced and verified.

## Domain Subfolders
| Domain | Runner Script | Oracle / Reference | Test Targets |
|---|---|---|---|
| **Grid** | [`grid/run.ps1`](grid/run.ps1) | `storytold/gridcraft` (`crates/core`, `crates/model`, `crates/engine`) | `arunika-grid` (unit + `oracle_gridcraft`), `arunika-tool-runtime` (`grid::tests`), `apps` (`grid.test.ts`) |
| **OpenCode Parity** | [`../parity/run-conformance.mjs`](../parity/run-conformance.mjs) | `test/parity/golden/` | `test/test-opencode-parity-e2e.mjs`, `test/test-opencode-harness-e2e.mjs` |
| **POS & Knowledge** | `npm run test:pos`, `npm run test:knowledge` | Local engine `:4096` | `test/test-pos-integration.ts`, `test/test-knowledge-e2e.ts` |

> **Note:** Build/CI gate scripts (`fast-gate.mjs`, `gate-plan.mjs`, `dev-app.cjs`, `sync-artcraft.cjs`) remain in `scripts/` so `.github/workflows/ci.yml` and `AGENTS.md` stay intact.
