#!/usr/bin/env node
import fs from "node:fs";

const args = process.argv.slice(2);
const forceFull = args.includes("--force-full");
const ciOutputs = args.includes("--ci-outputs");

const rawInput = fs.readFileSync(0, "utf8");
const files = rawInput
  .split(/\r?\n/)
  .map((s) => s.trim())
  .filter(Boolean);

const crates = new Set();
let runFrontend = forceFull;
let runCargoWorkspace = forceFull;
let runIntegration = forceFull;

if (forceFull || files.length === 0) {
  runFrontend = true;
  runCargoWorkspace = true;
  runIntegration = true;
} else {
  for (const f of files) {
    const lower = f.toLowerCase().replace(/\\/g, "/");
    if (lower.startsWith("apps/") || lower === "package.json" || lower === "package-lock.json") {
      runFrontend = true;
    }
    if (lower.startsWith("core/arunika-llm-runtime/")) {
      crates.add("arunika-llm-runtime");
    } else if (lower.startsWith("core/arunika-tool-runtime/")) {
      crates.add("arunika-tool-runtime");
    } else if (lower.startsWith("core/arunika-docs/")) {
      crates.add("arunika-docs");
      crates.add("arunika-tool-runtime");
      runIntegration = true;
    } else if (
      lower.startsWith("core/arunika-contracts/") ||
      lower.startsWith("core/arunika-engine/") ||
      lower.startsWith("src-tauri/") ||
      lower === "cargo.toml" ||
      lower === "cargo.lock"
    ) {
      runCargoWorkspace = true;
      runIntegration = true;
    }
  }
}

const testCratesArgs = runCargoWorkspace
  ? "--workspace"
  : [...crates].map((c) => `-p ${c}`).join(" ");

const runRust = runCargoWorkspace || crates.size > 0;

if (ciOutputs) {
  console.log(`frontend=${runFrontend}`);
  console.log(`rust=${runRust}`);
  console.log(`cargo_workspace=${runCargoWorkspace}`);
  console.log(`integration=${runIntegration}`);
  console.log(`test_crates_args=${testCratesArgs}`);
} else {
  console.log(JSON.stringify({ runFrontend, runRust, runCargoWorkspace, runIntegration, testCratesArgs }, null, 2));
}
