#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";

export function normalizeRepoPath(p) {
  return String(p || "")
    .trim()
    .replace(/^"+|"+$/g, "")
    .replace(/\\/g, "/");
}

export function parsePorcelainPaths(porcelainText) {
  const out = [];
  for (const line of String(porcelainText || "").split(/\r?\n/)) {
    if (!line.trim()) continue;
    const raw = line.slice(3).trim();
    const target = raw.includes(" -> ") ? raw.split(" -> ").pop() : raw;
    if (target) out.push(normalizeRepoPath(target));
  }
  return out;
}

export function computeChangedPlan(files, { forceFull = false } = {}) {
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
      const lower = normalizeRepoPath(f).toLowerCase();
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
      } else if (lower.startsWith("core/arunika-grid/")) {
        crates.add("arunika-grid");
        crates.add("arunika-tool-runtime");
      } else if (lower.startsWith("core/arunika-word/")) {
        crates.add("arunika-word");
      } else if (lower.startsWith("core/arunika-deck/")) {
        crates.add("arunika-deck");
        crates.add("arunika-tool-runtime");
      } else if (lower.startsWith("core/arunika-krilla/")) {
        crates.add("arunika-krilla");
        crates.add("arunika-deck");
      } else if (lower.startsWith("core/arunika-pdf/")) {
        crates.add("arunika-pdf");
        crates.add("arunika-doc-routes");
      } else if (lower.startsWith("core/arunika-doc-routes/")) {
        crates.add("arunika-doc-routes");
        crates.add("arunika-engine");
      } else if (lower.startsWith("core/arunika-engine/")) {
        crates.add("arunika-engine");
        runIntegration = true;
      } else if (lower.startsWith("core/arunika-webview/")) {
        crates.add("arunika-webview");
      } else if (lower.startsWith("core/arunika-ui/")) {
        crates.add("arunika-ui");
      } else if (
        lower.startsWith("core/arunika-contracts/") ||
        lower.startsWith("src-tauri/") ||
        lower === "cargo.toml" ||
        lower === "cargo.lock"
      ) {
        runCargoWorkspace = true;
        runIntegration = true;
      }
    }
  }

  const crateList = [...crates];
  const testCratesArgs = runCargoWorkspace
    ? "--workspace"
    : crateList.map((c) => `-p ${c}`).join(" ");
  const runRust = runCargoWorkspace || crateList.length > 0;

  return {
    runFrontend,
    runRust,
    runCargoWorkspace,
    runIntegration,
    crates: crateList,
    testCratesArgs,
  };
}

const isCli =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(import.meta.filename);

if (isCli) {
  const args = process.argv.slice(2);
  const forceFull = args.includes("--force-full");
  const ciOutputs = args.includes("--ci-outputs");

  const rawInput = fs.readFileSync(0, "utf8");
  const files = rawInput
    .split(/\r?\n/)
    .map(normalizeRepoPath)
    .filter(Boolean);

  const plan = computeChangedPlan(files, { forceFull });

  if (ciOutputs) {
    console.log(`frontend=${plan.runFrontend}`);
    console.log(`rust=${plan.runRust}`);
    console.log(`cargo_workspace=${plan.runCargoWorkspace}`);
    console.log(`integration=${plan.runIntegration}`);
    console.log(`test_crates_args=${plan.testCratesArgs}`);
  } else {
    console.log(JSON.stringify(plan, null, 2));
  }
}
