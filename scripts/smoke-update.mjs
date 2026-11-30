// Proves the in-app update on Windows against the published update list: installs an earlier release,
// asks the running app to check, download and "Close and update", then confirms the new version runs.
// Usage: node scripts/smoke-update.mjs <earlier installer> <expected new version>
// The installer's own buttons cannot be pressed here, so after seeing it start it is run again silently.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const PORT = 9222;
const WAIT_MS = 120_000;
const STEP_MS = 1000;

const [earlier, expected] = process.argv.slice(2);
if (process.platform !== "win32" || !earlier || !expected) {
  console.error("Windows only. Usage: node scripts/smoke-update.mjs <earlier installer> <expected version>");
  process.exit(1);
}
const exe = join(process.env.LOCALAPPDATA, "Kola Hub", "kola-hub.exe");

function silentInstall(file, args) {
  const run = spawnSync(file, args, { stdio: "inherit" });
  if (run.status !== 0) throw new Error(`Install failed with code ${run.status}`);
}

async function until(what, probe) {
  const deadline = Date.now() + WAIT_MS;
  let last;
  while (Date.now() < deadline) {
    try {
      const found = await probe();
      if (found) return found;
    } catch (error) {
      last = error;
    }
    await sleep(STEP_MS);
  }
  throw new Error(`Timed out waiting for ${what}${last ? `: ${last.message}` : ""}`);
}

function powershell(query) {
  return execFileSync("powershell", ["-NoProfile", "-Command", query], { encoding: "utf8" });
}

/** The window's debugging port. The registry entry reaches a web view that ignores the variable. */
function openDebugPort() {
  const policy = "HKCU:\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
  powershell(`New-Item -Path '${policy}' -Force | Out-Null; Set-ItemProperty -Path '${policy}' -Name 'kola-hub.exe' -Value '--remote-debugging-port=${PORT}'`);
}

/** Says what was running, so a failure on a build machine can be understood. */
function describeProcesses() {
  return powershell(
    "Get-CimInstance Win32_Process | Where-Object { $_.Name -in 'kola-hub.exe','msedgewebview2.exe' } | ForEach-Object { '{0} {1}' -f $_.Name, $_.CommandLine }",
  );
}

/** Starts the app and returns a way to run its own commands from inside its window. */
async function launch() {
  const app = spawn(exe, [], {
    env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
    stdio: "ignore",
  });
  const page = await until("the app window", async () => {
    const targets = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json();
    return targets.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
  }).catch((error) => {
    console.error(describeProcesses());
    throw error;
  });
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", reject, { once: true });
  });
  let id = 0;
  const evaluate = (expression) =>
    new Promise((resolve, reject) => {
      const mine = ++id;
      const listen = ({ data }) => {
        const message = JSON.parse(data);
        if (message.id !== mine) return;
        socket.removeEventListener("message", listen);
        const failed = message.error ?? message.result.exceptionDetails;
        if (failed) reject(new Error(JSON.stringify(failed)));
        else resolve(message.result.result.value);
      };
      socket.addEventListener("message", listen);
      socket.send(JSON.stringify({ id: mine, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
    });
  await until("the app commands", () => evaluate("Boolean(window.__TAURI__?.core)"));
  const invoke = (command, args = {}) =>
    evaluate(`window.__TAURI__.core.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  return { app, evaluate, invoke };
}

function installerProcesses() {
  const query =
    "Get-CimInstance Win32_Process | Where-Object { $_.Name -like 'Kola-Hub-*-setup.exe' } | ForEach-Object { '{0}|{1}|{2}' -f $_.ProcessId, $_.ExecutablePath, $_.CommandLine }";
  return powershell(query)
    .split(/\r?\n/)
    .filter(Boolean)
    .map((line) => {
      const [pid, path, command] = line.split("|");
      return { pid: Number(pid), path, command };
    });
}

silentInstall(earlier, ["/S"]);
openDebugPort();
const first = await launch();
const before = (await first.invoke("app_info")).version;
console.log(`Running version ${before}`);
const checked = await first.invoke("update_check", { asked: true });
if (checked.offer?.version !== expected) throw new Error(`Expected an offer of ${expected}, got ${JSON.stringify(checked)}`);
console.log(`Offered ${checked.offer.version}, ${checked.offer.size} bytes`);
const downloaded = await first.invoke("update_download");
if (!downloaded.offer?.downloaded) throw new Error(`Download did not finish: ${JSON.stringify(downloaded)}`);
console.log("Downloaded and checked against the signed list");
const closed = new Promise((resolve) => first.app.once("exit", resolve));
// The window closes during this call, so its answer may never come back.
void first.evaluate("void window.__TAURI__.core.invoke('update_install')").catch(() => {});
await Promise.race([closed, sleep(WAIT_MS).then(() => Promise.reject(new Error("The app did not close")))]);
console.log("The app closed");
const [installer] = await until("the installer to start", () => {
  const found = installerProcesses();
  return found.length > 0 && found;
});
if (!installer.command.includes("/UPDATE")) throw new Error(`Unexpected command: ${installer.command}`);
console.log("The app started its downloaded installer in update mode");
execFileSync("taskkill", ["/PID", String(installer.pid), "/T", "/F"]);
await sleep(STEP_MS);
silentInstall(installer.path, ["/UPDATE", "/S"]);

const second = await launch();
const after = (await second.invoke("app_info")).version;
if (after !== expected) throw new Error(`Still running ${after}`);
const again = await second.invoke("update_check", { asked: true });
if (again.offer) throw new Error(`The newest version still offers ${again.offer.version}`);
console.log(`Updated from ${before} to ${after}`);
second.app.kill();
process.exit(0);
