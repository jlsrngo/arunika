#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import path from "node:path";
import { computeChangedPlan, normalizeRepoPath, parsePorcelainPaths } from "./gate-plan.mjs";

const REPO_ROOT = path.resolve(import.meta.dirname, "..");
const args = process.argv.slice(2);
const changedMode = args.includes("--changed");
const dryRun = args.includes("--dry-run");
const baseArg = (() => {
  const eq = args.find((a) => a.startsWith("--base="));
  if (eq) return eq.slice("--base=".length);
  const idx = args.indexOf("--base");
  return idx !== -1 && args[idx + 1] ? args[idx + 1] : null;
})();

function git(gitArgs) {
  const r = spawnSync("git", gitArgs, { cwd: REPO_ROOT, encoding: "utf8" });
  return r.status === 0 ? r.stdout.trimEnd() : "";
}

function resolveChangedFiles() {
  if (baseArg) {
    return git(["diff", "--name-only", `${baseArg}...HEAD`])
      .split(/\r?\n/)
      .map(normalizeRepoPath)
      .filter(Boolean);
  }
  const porcelain = parsePorcelainPaths(git(["status", "--porcelain"]));
  if (porcelain.length > 0) return porcelain;
  const ahead = git(["diff", "--name-only", "origin/main...HEAD"])
    .split(/\r?\n/)
    .map(normalizeRepoPath)
    .filter(Boolean);
  if (ahead.length > 0) return ahead;
  return git(["diff", "--name-only", "HEAD~1..HEAD"])
    .split(/\r?\n/)
    .map(normalizeRepoPath)
    .filter(Boolean);
}

const files = changedMode ? resolveChangedFiles() : [];
const plan = computeChangedPlan(files, { forceFull: !changedMode });

console.log("[fast-gate] Changed files:", files.length ? files.join(", ") : "(none)");
console.log("[fast-gate] Plan:", JSON.stringify(plan));

if (dryRun) process.exit(0);

function execStep(cmd, cmdArgs, cwd = REPO_ROOT) {
  const res = spawnSync(cmd, cmdArgs, { cwd, stdio: "inherit", shell: process.platform === "win32" });
  if (res.status !== 0) process.exit(res.status ?? 1);
}

if (!plan.runFrontend && !plan.runRust) {
  console.log("[fast-gate] No code or frontend changes detected; skipping tests.");
  process.exit(0);
}

if (plan.runFrontend) {
  execStep("npm", ["run", "build", "-w", "apps"]);
}

if (plan.runRust) {
  const cargoArgs = ["test", ...plan.testCratesArgs.split(" ").filter(Boolean)];
  execStep("cargo", cargoArgs);
  if (plan.runIntegration && !plan.runCargoWorkspace) {
    execStep("cargo", ["test", "-p", "arunika-engine", "--test", "runtime_integration"]);
  }
}
