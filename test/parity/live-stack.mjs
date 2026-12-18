import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import crypto from "node:crypto";
import { spawn, execSync } from "node:child_process";

export function resolveEngineBinary(repoRoot) {
  const exe = process.platform === "win32" ? "arunika-engine.exe" : "arunika-engine";
  const candidates = [
    path.join(repoRoot, "target", "debug", exe),
    path.join(repoRoot, "target", "release", exe),
  ].filter((p) => fs.existsSync(p));
  if (candidates.length === 0) {
    throw new Error(`arunika-engine binary not found under target/debug or target/release. Run "cargo build -p arunika-engine --bin arunika-engine" first.`);
  }
  candidates.sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs);
  return candidates[0];
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.unref();
    srv.on("error", reject);
    srv.listen(0, "127.0.0.1", () => {
      const addr = srv.address();
      const port = typeof addr === "object" && addr ? addr.port : 0;
      srv.close(() => resolve(port));
    });
  });
}

function killProcessTree(child) {
  if (!child || child.pid === undefined) return;
  try {
    if (process.platform === "win32") {
      execSync(`taskkill /F /T /PID ${child.pid}`, { stdio: "ignore", windowsHide: true });
    } else {
      child.kill("SIGKILL");
    }
  } catch {}
}

async function waitForHealth(url, headers, timeoutMs, hasExited, getLogs) {
  const deadline = Date.now() + timeoutMs;
  let lastErr = "no response";
  while (Date.now() < deadline) {
    if (hasExited()) throw new Error(`Process exited before ${url} became ready.\nLogs:\n${getLogs()}`);
    try {
      const res = await fetch(url, { headers, signal: AbortSignal.timeout(5000) });
      if (res.ok) return;
      lastErr = `status=${res.status}`;
    } catch (err) {
      lastErr = err instanceof Error ? err.message : String(err);
    }
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error(`Timed out waiting for ${url}: ${lastErr}\nLogs:\n${getLogs()}`);
}

export async function startLiveStack(options = {}) {
  const repoRoot = process.cwd();
  const bin = resolveEngineBinary(repoRoot);
  const port = options.enginePort ?? (await getFreePort());
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "arunika-parity-"));
  const homeDir = path.join(tempRoot, "home");
  const workspaceDir = path.join(tempRoot, "workspace");
  const configDir = path.join(homeDir, ".config", "arunika");
  const dataDir = path.join(homeDir, ".local", "share", "arunika");
  const dotDir = path.join(homeDir, ".arunika");
  fs.mkdirSync(workspaceDir, { recursive: true });
  fs.mkdirSync(configDir, { recursive: true });
  fs.mkdirSync(dataDir, { recursive: true });
  fs.mkdirSync(dotDir, { recursive: true });

  const cfg = options.arunikaConfig ?? options.aetheriaConfig ?? {};
  fs.writeFileSync(path.join(configDir, "arunika.json"), JSON.stringify(cfg, null, 2));

  const authUser = "e2e";
  const authPass = crypto.randomBytes(12).toString("base64url");
  const authHeader = "Basic " + Buffer.from(`${authUser}:${authPass}`).toString("base64");
  const logs = [];
  let exited = false;

  const child = spawn(bin, ["serve", "--port", String(port)], {
    cwd: repoRoot,
    env: {
      ...process.env,
      HOME: homeDir,
      USERPROFILE: homeDir,
      XDG_CONFIG_HOME: path.join(homeDir, ".config"),
      XDG_DATA_HOME: path.join(homeDir, ".local", "share"),
      LOCALAPPDATA: path.join(homeDir, "AppData", "Local"),
      ARUNIKA_ROOT: repoRoot,
      ARUNIKA_HEADLESS: "1",
      ARUNIKA_SERVER_USERNAME: authUser,
      ARUNIKA_SERVER_PASSWORD: authPass,
      ...(options.env ?? {}),
    },
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  });

  child.stdout?.on("data", (d) => logs.push(d.toString()));
  child.stderr?.on("data", (d) => logs.push(d.toString()));
  child.on("exit", () => { exited = true; });

  const engineUrl = `http://127.0.0.1:${port}`;
  try {
    await waitForHealth(`${engineUrl}/api/health`, { Authorization: authHeader }, 15_000, () => exited, () => logs.join(""));
  } catch (err) {
    killProcessTree(child);
    throw err;
  }

  return {
    engineUrl,
    workspaceDir,
    authHeader,
    engineLogs: () => logs.join(""),
    stop: async () => {
      killProcessTree(child);
      try { fs.rmSync(tempRoot, { recursive: true, force: true }); } catch {}
    },
  };
}
