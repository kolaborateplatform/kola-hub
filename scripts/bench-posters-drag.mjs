#!/usr/bin/env node
// Benchmarks Posters drag performance (whole-item drag and single-anchor point drag)
// against the built browser preview (`pnpm run build:preview`) using headless Chrome
// and the Chrome DevTools Protocol over Node built-ins only.
//
// Usage:
//   pnpm run build:preview
//   node scripts/bench-posters-drag.mjs [--runs 8] [--warmup 2] [--steps 120] [--cpu-throttle 1] [--fixture all|F1|F2|F3] [--json] [--browser /path/to/chrome]

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync } from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const DIST_DIR = path.join(ROOT, "ui", "dist");

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
  ".png": "image/png",
  ".txt": "text/plain; charset=utf-8",
};

function parseArgs(argv) {
  const opts = {
    runs: 8,
    warmup: 2,
    steps: 120,
    maxDragMs: 2500,
    cpuThrottle: 1,
    fixture: "ALL",
    json: false,
    noSandbox: process.platform === "linux",
    browser: process.env.CHROME_BIN || "",
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--runs") opts.runs = Number(argv[++i]);
    else if (a === "--warmup") opts.warmup = Number(argv[++i]);
    else if (a === "--steps") opts.steps = Number(argv[++i]);
    else if (a === "--max-drag-ms") opts.maxDragMs = Number(argv[++i]);
    else if (a === "--cpu-throttle") opts.cpuThrottle = Number(argv[++i]);
    else if (a === "--fixture") opts.fixture = String(argv[++i] || "all").toUpperCase();
    else if (a === "--browser") opts.browser = String(argv[++i] || "");
    else if (a === "--no-sandbox") opts.noSandbox = true;
    else if (a === "--json") opts.json = true;
    else if (a === "--help" || a === "-h") {
      console.log(
        "Usage: node scripts/bench-posters-drag.mjs [--runs 8] [--warmup 2] [--steps 120] [--cpu-throttle 1] [--fixture all|F1|F2|F3] [--no-sandbox] [--json] [--browser /path]",
      );
      process.exit(0);
    } else {
      throw new Error(`Unknown option: ${a}`);
    }
  }
  return opts;
}

function findBrowser(explicit) {
  if (explicit) {
    if (!existsSync(explicit)) throw new Error(`Browser not found at ${explicit}`);
    return explicit;
  }
  const candidates =
    process.platform === "darwin"
      ? [
          "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
          "/Applications/Chromium.app/Contents/MacOS/Chromium",
          "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ]
      : process.platform === "win32"
        ? [
            "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
            "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
            "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
            "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
          ]
        : [
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/microsoft-edge",
          ];
  for (const p of candidates) {
    if (existsSync(p)) return p;
  }
  throw new Error(
    "No Chromium-based browser found. Install Chrome/Chromium/Edge or pass --browser /path/to/browser.",
  );
}

function startStaticServer(dir) {
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      const urlPath = (req.url || "/").split("?")[0];
      const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
      const filePath = path.resolve(dir, rel);
      if (!filePath.startsWith(dir) || !existsSync(filePath) || statSync(filePath).isDirectory()) {
        res.writeHead(404);
        res.end("Not found");
        return;
      }
      const ext = path.extname(filePath).toLowerCase();
      res.writeHead(200, {
        "Content-Type": MIME[ext] || "application/octet-stream",
        "Cache-Control": "no-store",
      });
      res.end(readFileSync(filePath));
    });
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      resolve({ server, port: addr.port, url: `http://127.0.0.1:${addr.port}/` });
    });
  });
}

function launchBrowser(bin, userDataDir, noSandbox) {
  return new Promise((resolve, reject) => {
    const isHeadlessShell = path.basename(bin).includes("headless-shell");
    const args = [
      ...(isHeadlessShell ? [] : ["--headless=new"]),
      "--remote-debugging-port=0",
      `--user-data-dir=${userDataDir}`,
      "--window-size=1366,768",
      "--no-first-run",
      "--no-default-browser-check",
      "--disable-background-timer-throttling",
      "--disable-renderer-backgrounding",
      "--disable-backgrounding-occluded-windows",
      "--disable-extensions",
      "--disable-component-update",
      "about:blank",
    ];
    if (noSandbox) args.push("--no-sandbox");
    const proc = spawn(bin, args, { stdio: ["ignore", "pipe", "pipe"] });
    let stderr = "";
    let settled = false;
    const timer = setTimeout(() => {
      if (!settled) {
        settled = true;
        proc.kill("SIGKILL");
        reject(new Error(`Timed out waiting for browser DevTools endpoint.\n${stderr}`));
      }
    }, 15000);

    proc.stderr.on("data", (chunk) => {
      stderr += chunk.toString("utf8");
      const m = stderr.match(/DevTools listening on (ws:\/\/[^\s]+)/);
      if (m && !settled) {
        settled = true;
        clearTimeout(timer);
        resolve({ proc, browserWsUrl: m[1] });
      }
    });
    proc.on("exit", (code) => {
      if (!settled) {
        settled = true;
        clearTimeout(timer);
        reject(new Error(`Browser exited early (code ${code}).\n${stderr}`));
      }
    });
    proc.on("error", (err) => {
      if (!settled) {
        settled = true;
        clearTimeout(timer);
        reject(err);
      }
    });
  });
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id !== undefined) {
        const p = this.pending.get(msg.id);
        if (p) {
          this.pending.delete(msg.id);
          if (msg.error) p.reject(new Error(`CDP ${p.method}: ${msg.error.message}`));
          else p.resolve(msg.result);
        }
      } else if (msg.method) {
        const set = this.listeners.get(msg.method);
        if (set) {
          for (const fn of set) fn(msg.params);
        }
      }
    });
    ws.addEventListener("close", () => {
      for (const p of this.pending.values()) p.reject(new Error("CDP connection closed"));
      this.pending.clear();
    });
  }

  static connect(wsUrl) {
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(wsUrl);
      const onOpen = () => {
        ws.removeEventListener("error", onErr);
        resolve(new CdpClient(ws));
      };
      const onErr = (e) => {
        ws.removeEventListener("open", onOpen);
        reject(new Error(`WebSocket error connecting to ${wsUrl}: ${e.message || e}`));
      };
      ws.addEventListener("open", onOpen, { once: true });
      ws.addEventListener("error", onErr, { once: true });
    });
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, method });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  on(method, fn) {
    let set = this.listeners.get(method);
    if (!set) {
      set = new Set();
      this.listeners.set(method, set);
    }
    set.add(fn);
    return () => set.delete(fn);
  }

  async eval(expression) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (res.exceptionDetails) {
      const text =
        res.exceptionDetails.exception?.description ||
        res.exceptionDetails.text ||
        "Runtime evaluation failed";
      throw new Error(text);
    }
    return res.result?.value;
  }

  close() {
    try {
      this.ws.close();
    } catch {
      // ignore
    }
  }
}

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

function percentile(sorted, p) {
  if (sorted.length === 0) return 0;
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[idx];
}

function summariseSamples(samples) {
  if (samples.length === 0) {
    return { count: 0, p50: 0, p95: 0, p99: 0, max: 0, over16: 0, over33: 0, over50: 0 };
  }
  const sorted = [...samples].sort((a, b) => a - b);
  return {
    count: sorted.length,
    p50: Number(percentile(sorted, 50).toFixed(2)),
    p95: Number(percentile(sorted, 95).toFixed(2)),
    p99: Number(percentile(sorted, 99).toFixed(2)),
    max: Number(sorted[sorted.length - 1].toFixed(2)),
    over16: sorted.filter((v) => v > 16.7).length,
    over33: sorted.filter((v) => v > 33.3).length,
    over50: sorted.filter((v) => v > 50.0).length,
  };
}

// Deterministic synthetic fixtures matching spikes.md section 5 and docs/contracts/design.md.
// Coordinates inside path subpaths are whole hundredths of a mm from item top-left.
function makeSpiralPath(pointCount, boxX, boxY, boxW, boxH) {
  const cx = (boxW * 10) / 2;
  const cy = (boxH * 10) / 2;
  const rx = (boxW * 10) * 0.44;
  const ry = (boxH * 10) * 0.44;
  const segCount = pointCount - 1;
  const turns = Math.max(2, Math.round(Math.sqrt(pointCount) / 3));

  const pt = (i) => {
    const t = i / segCount;
    const angle = t * Math.PI * 2 * turns;
    const r = 0.15 + 0.85 * t;
    return [Math.round(cx + Math.cos(angle) * rx * r), Math.round(cy + Math.sin(angle) * ry * r)];
  };

  const start = pt(0);
  const segments = [];
  let prev = start;
  for (let i = 1; i <= segCount; i++) {
    const curr = pt(i);
    const dx = curr[0] - prev[0];
    const dy = curr[1] - prev[1];
    const c1x = Math.round(prev[0] + dx / 3 - dy * 0.12);
    const c1y = Math.round(prev[1] + dy / 3 + dx * 0.12);
    const c2x = Math.round(prev[0] + (dx * 2) / 3 + dy * 0.12);
    const c2y = Math.round(prev[1] + (dy * 2) / 3 - dx * 0.12);
    segments.push([c1x, c1y, c2x, c2y, curr[0], curr[1]]);
    prev = curr;
  }

  return {
    id: 0,
    kind: "path",
    x: boxX,
    y: boxY,
    w: boxW,
    h: boxH,
    fill: "greenLight",
    stroke: "greenDark",
    strokeWidth: 12,
    cap: "round",
    join: "round",
    fillRule: "nonzero",
    subpaths: [{ closed: true, start, segments }],
  };
}

function buildFixture(name) {
  if (name === "F1") {
    return {
      name: "F1",
      label: "1 path x 5,000 points",
      items: [makeSpiralPath(5000, 200, 300, 1700, 2200)],
      targetIndex: 0,
    };
  }
  const paths = [];
  for (let row = 0; row < 10; row++) {
    for (let col = 0; col < 10; col++) {
      const x = 100 + col * 190;
      const y = 140 + row * 260;
      paths.push(makeSpiralPath(50, x, y, 160, 220));
    }
  }
  if (name === "F2") {
    return {
      name: "F2",
      label: "100 paths x 50 points (5,000 pts)",
      items: paths,
      targetIndex: 34,
    };
  }
  if (name === "F3") {
    const items = [...paths];
    for (let i = 0; i < 20; i++) {
      items.push({
        id: 0,
        kind: "text",
        x: 120 + (i % 4) * 470,
        y: 120 + Math.floor(i / 4) * 540,
        w: 420,
        h: 120,
        text: `Poster label ${i + 1}`,
        size: 55,
        bold: i % 2 === 0,
        align: "left",
        color: "black",
      });
    }
    const pics = ["pic-stall", "pic-logo"];
    for (let i = 0; i < 5; i++) {
      items.push({
        id: 0,
        kind: "picture",
        x: 160 + i * 360,
        y: 2560,
        w: 300,
        h: 240,
        pictureId: pics[i % pics.length],
        alt: `Sample photo ${i + 1}`,
        fit: "cover",
      });
    }
    return {
      name: "F3",
      label: "100 paths (5,000 pts) + 20 text + 5 pictures",
      items,
      targetIndex: 34,
    };
  }
  throw new Error(`Unknown fixture: ${name}`);
}

async function getPerfMetrics(cdp) {
  const { metrics } = await cdp.send("Performance.getMetrics");
  const map = Object.fromEntries(metrics.map((m) => [m.name, m.value]));
  return {
    nodes: map.Nodes ?? 0,
    jsHeapMb: Number(((map.JSHeapUsedSize ?? 0) / (1024 * 1024)).toFixed(2)),
  };
}

async function openFixtureInEditor(cdp, fixture) {
  return cdp.eval(`(async () => {
    const { navigate, state } = await import("/state.js");
    const { designApi } = await import("/screens/posters/api.js");
    const { ui, redraw, closeDesign } = await import("/screens/posters/store.js");
    const { loadPictures } = await import("/screens/posters/pictures.js");

    if (ui.open) await closeDesign();
    navigate("posters");
    await new Promise((r) => setTimeout(r, 80));

    const projectId = state.activeProject?.id;
    if (!projectId) throw new Error("No active mock project");

    const created = await designApi.create(projectId, ${JSON.stringify(`Bench ${fixture.name}`)}, "blank");
    const opened = await designApi.open(projectId, created.id);
    const items = ${JSON.stringify(fixture.items)};
    let lastState = opened.state;
    const createdIds = [];
    for (const item of items) {
      lastState = await designApi.apply(opened.sessionId, { kind: "addItem", item });
      createdIds.push(lastState.created[0]);
    }
    const targetId = createdIds[${fixture.targetIndex}];
    ui.open = {
      sessionId: opened.sessionId,
      projectId,
      fileId: created.id,
      fileName: opened.fileName,
      state: lastState,
      selectedId: targetId,
      selectedIds: [targetId],
      recovered: false,
      recoveryKeptAside: false,
      itemDraft: null,
      titleDraft: null,
      zoom: 1,
      panX: 0,
      panY: 0,
      tool: "select",
      panelTab: "edit",
      editingPathId: null,
    };
    loadPictures(opened.sessionId, lastState.pictures);
    redraw();
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    return { targetId, itemCount: lastState.items.length };
  })()`);
}

async function prepareMode(cdp, targetId, mode) {
  return cdp.eval(`(async () => {
    const { ui, redraw } = await import("/screens/posters/store.js");
    if (!ui.open) throw new Error("No open design");
    ui.open.tool = "select";
    if (${JSON.stringify(mode)} === "point-drag") {
      ui.open.selectedId = ${targetId};
      ui.open.selectedIds = [${targetId}];
      ui.open.editingPathId = ${targetId};
    } else {
      ui.open.selectedId = null;
      ui.open.selectedIds = [];
      ui.open.editingPathId = null;
    }
    redraw();
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));

    const stage = document.querySelector(".ps-stage");
    const svg = stage?.querySelector("svg");
    if (!stage || !svg) throw new Error("Posters SVG stage not found");
    const stageRect = stage.getBoundingClientRect();

    if (${JSON.stringify(mode)} === "item-drag") {
      const g = svg.querySelector('g[data-item-id="${targetId}"]');
      const pathEl = g?.querySelector("path");
      if (!g || !pathEl) throw new Error("Target path element not found");
      const totalLen = pathEl.getTotalLength();
      const ctm = pathEl.getScreenCTM();
      if (!ctm) throw new Error("Could not compute screen CTM for target path");
      let hit = null;
      for (const frac of [0.5, 0.25, 0.75, 0.1, 0.9, 0.33, 0.66]) {
        const pt = pathEl.getPointAtLength(totalLen * frac);
        const cx = pt.x * ctm.a + pt.y * ctm.c + ctm.e;
        const cy = pt.x * ctm.b + pt.y * ctm.d + ctm.f;
        const el = document.elementFromPoint(cx, cy);
        if (el && el.closest('g[data-item-id="${targetId}"]')) {
          hit = { x: cx, y: cy };
          break;
        }
      }
      if (!hit) {
        throw new Error("Could not find an unobstructed hit point on target item ${targetId}");
      }
      return {
        startX: hit.x,
        startY: hit.y,
        stageRect: { left: stageRect.left, top: stageRect.top, width: stageRect.width, height: stageRect.height },
      };
    }

    // point-drag: find an anchor rect cleanly inside the stage viewport.
    const anchors = Array.from(svg.querySelectorAll('[data-point-overlay] [data-pt-kind="anchor"]'));
    if (anchors.length === 0) throw new Error("No point-edit anchor handles rendered");
    const pick = anchors[Math.min(Math.floor(anchors.length / 2), anchors.length - 1)];
    const r = pick.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    const el = document.elementFromPoint(cx, cy);
    if (!el || !el.closest('[data-pt-kind="anchor"]')) {
      // Pick the topmost anchor (last drawn) if overlapping anchors sit on top.
      const last = anchors[anchors.length - 1];
      const lr = last.getBoundingClientRect();
      return {
        startX: lr.left + lr.width / 2,
        startY: lr.top + lr.height / 2,
        anchorCount: anchors.length,
        stageRect: { left: stageRect.left, top: stageRect.top, width: stageRect.width, height: stageRect.height },
      };
    }
    return {
      startX: cx,
      startY: cy,
      anchorCount: anchors.length,
      stageRect: { left: stageRect.left, top: stageRect.top, width: stageRect.width, height: stageRect.height },
    };
  })()`);
}

async function runSingleDrag(cdp, targetId, mode, startX, startY, steps, maxDragMs) {
  // Install in-page rAF, input-to-frame, and longtask probes.
  await cdp.eval(`(() => {
    const stage = document.querySelector(".ps-stage");
    const svg = stage.querySelector("svg");
    const g = svg.querySelector('g[data-item-id="${targetId}"]');
    const pathEl = g?.querySelector("path");
    const initialD = pathEl ? pathEl.getAttribute("d") : null;
    const initialTransform = g ? g.getAttribute("transform") : null;

    const frameDeltas = [];
    const inputToPaint = [];
    const longTasks = [];
    let running = true;
    let lastRaf = 0;
    let pendingMoveTs = null;
    let paintedMoveTs = null;
    let moveEvents = 0;
    let sawLiveChange = false;

    const onMove = (ev) => {
      moveEvents++;
      if (pendingMoveTs === null) pendingMoveTs = ev.timeStamp;
    };
    stage.addEventListener("pointermove", onMove, true);

    let observer = null;
    if (typeof PerformanceObserver !== "undefined") {
      try {
        observer = new PerformanceObserver((list) => {
          for (const entry of list.getEntries()) longTasks.push(entry.duration);
        });
        observer.observe({ entryTypes: ["longtask"] });
      } catch {
        observer = null;
      }
    }

    const tick = (now) => {
      if (!running) return;
      if (lastRaf > 0) frameDeltas.push(now - lastRaf);
      lastRaf = now;
      if (paintedMoveTs !== null) {
        inputToPaint.push(Math.max(0, now - paintedMoveTs));
        paintedMoveTs = null;
      }
      if (pendingMoveTs !== null) {
        paintedMoveTs = pendingMoveTs;
        pendingMoveTs = null;
      }
      if (!sawLiveChange) {
        if (${JSON.stringify(mode)} === "item-drag") {
          const curTr = g?.getAttribute("transform") ?? null;
          if (curTr && curTr !== initialTransform) sawLiveChange = true;
        } else {
          const curD = pathEl?.getAttribute("d") ?? null;
          if (curD && curD !== initialD) sawLiveChange = true;
        }
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);

    window.__khBenchStop = () => {
      running = false;
      stage.removeEventListener("pointermove", onMove, true);
      if (observer) observer.disconnect();
      return {
        frameDeltas,
        inputToPaint,
        longTasks,
        moveEvents,
        sawLiveChange,
        liveNodes: document.getElementsByTagName("*").length,
      };
    };
  })()`);

  // Move cursor to start and press down.
  await cdp.send("Input.dispatchMouseEvent", {
    type: "mouseMoved",
    x: startX,
    y: startY,
    button: "none",
    buttons: 0,
  });
  await cdp.send("Input.dispatchMouseEvent", {
    type: "mousePressed",
    x: startX,
    y: startY,
    button: "left",
    buttons: 1,
    clickCount: 1,
  });

  // Drag in a closed circle of radius ~45px over ~2s so repeated runs stay centered in the viewport
  // regardless of frame rate.
  const radius = 45;
  const durationMs = Math.min(maxDragMs, (steps / 60) * 1000);
  const startWall = performance.now();
  let curX = startX;
  let curY = startY;
  let movesSent = 0;

  for (let i = 1; i <= steps; i++) {
    const targetElapsed = i * (1000 / 60);
    const nowElapsed = performance.now() - startWall;
    if (nowElapsed >= durationMs) break;
    if (targetElapsed > nowElapsed) {
      await sleep(targetElapsed - nowElapsed);
    }
    const progress = Math.min(1, (performance.now() - startWall) / durationMs);
    const angle = progress * Math.PI * 2;
    curX = startX + Math.round(Math.sin(angle) * radius);
    curY = startY + Math.round((1 - Math.cos(angle)) * radius * 0.5);
    await cdp.send("Input.dispatchMouseEvent", {
      type: "mouseMoved",
      x: curX,
      y: curY,
      button: "left",
      buttons: 1,
    });
    movesSent++;
  }

  // Allow final rAF to flush before stopping measurement.
  await sleep(32);
  const probe = await cdp.eval("window.__khBenchStop()");

  // Measure pointerup commit + redraw latency.
  const upStart = performance.now();
  await cdp.send("Input.dispatchMouseEvent", {
    type: "mouseReleased",
    x: curX,
    y: curY,
    button: "left",
    buttons: 0,
    clickCount: 1,
  });
  await cdp.eval(`new Promise((r) => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(r)), 0))`);
  const commitMs = Number((performance.now() - upStart).toFixed(2));

  return { ...probe, movesSent, commitMs };
}

async function benchmarkScenario(cdp, fixture, mode, opts) {
  const { targetId } = await openFixtureInEditor(cdp, fixture);
  const memBefore = await getPerfMetrics(cdp);

  const allFrames = [];
  const allInputToPaint = [];
  const allLongTasks = [];
  const allCommits = [];
  let totalMovesSent = 0;
  let peakHeapMb = memBefore.jsHeapMb;
  let peakNodes = memBefore.nodes;
  let liveNodes = 0;

  const totalRuns = opts.warmup + opts.runs;
  for (let r = 0; r < totalRuns; r++) {
    const pos = await prepareMode(cdp, targetId, mode);
    const res = await runSingleDrag(cdp, targetId, mode, pos.startX, pos.startY, opts.steps, opts.maxDragMs);
    if (!res.sawLiveChange) {
      throw new Error(
        `Drag produced no live SVG update on ${fixture.name} ${mode} (run ${r + 1}/${totalRuns}). Check hit-testing.`,
      );
    }
    const memNow = await getPerfMetrics(cdp);
    if (memNow.jsHeapMb > peakHeapMb) peakHeapMb = memNow.jsHeapMb;
    if (memNow.nodes > peakNodes) peakNodes = memNow.nodes;
    if (res.liveNodes > liveNodes) liveNodes = res.liveNodes;

    if (r >= opts.warmup) {
      allFrames.push(...res.frameDeltas);
      allInputToPaint.push(...res.inputToPaint);
      allLongTasks.push(...res.longTasks);
      allCommits.push(res.commitMs);
      totalMovesSent += res.movesSent;
    }
  }

  const memAfter = await getPerfMetrics(cdp);
  const frames = summariseSamples(allFrames);
  const inputToPaint = summariseSamples(allInputToPaint);
  const commits = summariseSamples(allCommits);
  const maxLongTask = allLongTasks.length ? Number(Math.max(...allLongTasks).toFixed(2)) : 0;

  return {
    fixture: fixture.name,
    fixtureLabel: fixture.label,
    mode,
    runs: opts.runs,
    warmup: opts.warmup,
    movesSent: totalMovesSent,
    frames,
    inputToPaint,
    longTasks: { count: allLongTasks.length, maxMs: maxLongTask },
    commitMs: { p50: commits.p50, max: commits.max },
    memory: {
      beforeMb: memBefore.jsHeapMb,
      peakMb: peakHeapMb,
      afterMb: memAfter.jsHeapMb,
      liveNodes,
      nodesPeak: peakNodes,
      nodesAfter: memAfter.nodes,
    },
    passes50msP95: frames.p95 <= 50.0,
  };
}

function formatTable(results) {
  const header =
    "| Fixture | Operation | Frames | rAF p50 (ms) | rAF p95 (ms) | rAF p99 (ms) | rAF max (ms) | >50 ms | Input->paint p95 (ms) | Long tasks (max ms) | Drop commit p50/max (ms) | Live DOM nodes | JS heap before/peak/after (MB) | <=50 ms (p95) |";
  const sep =
    "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|";
  const rows = results.map((r) => {
    const verdict = r.passes50msP95 ? "PASS" : "FAIL";
    const lt = r.longTasks.count ? `${r.longTasks.count} (${r.longTasks.maxMs})` : "0";
    return `| ${r.fixture} (${r.fixtureLabel}) | ${r.mode} | ${r.frames.count} | ${r.frames.p50} | ${r.frames.p95} | ${r.frames.p99} | ${r.frames.max} | ${r.frames.over50} | ${r.inputToPaint.p95} | ${lt} | ${r.commitMs.p50} / ${r.commitMs.max} | ${r.memory.liveNodes} | ${r.memory.beforeMb} / ${r.memory.peakMb} / ${r.memory.afterMb} | ${verdict} |`;
  });
  return [header, sep, ...rows].join("\n");
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (!existsSync(path.join(DIST_DIR, "index.html")) || !existsSync(path.join(DIST_DIR, "mock.js"))) {
    throw new Error("Preview build missing in ui/dist. Run `pnpm run build:preview` first.");
  }

  const browserBin = findBrowser(opts.browser);
  const { server, url } = await startStaticServer(DIST_DIR);
  const userDataDir = mkdtempSync(path.join(os.tmpdir(), "kh-posters-bench-"));
  let proc = null;
  let cdp = null;

  try {
    const launched = await launchBrowser(browserBin, userDataDir, opts.noSandbox);
    proc = launched.proc;

    // Discover page target via HTTP /json/list on the same DevTools port.
    const wsUrlObj = new URL(launched.browserWsUrl);
    const listRes = await fetch(`http://${wsUrlObj.host}/json/list`);
    const targets = await listRes.json();
    const pageTarget = targets.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
    if (!pageTarget) throw new Error("No page target found in headless browser.");

    cdp = await CdpClient.connect(pageTarget.webSocketDebuggerUrl);
    const versionInfo = await cdp.send("Browser.getVersion").catch(() => ({ product: "unknown" }));
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Performance.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: 1366,
      height: 768,
      deviceScaleFactor: 1,
      mobile: false,
    });
    if (opts.cpuThrottle > 1) {
      await cdp.send("Emulation.setCPUThrottlingRate", { rate: opts.cpuThrottle });
    }

    const loadDone = new Promise((resolve) => {
      const off = cdp.on("Page.loadEventFired", () => {
        off();
        resolve();
      });
    });
    await cdp.send("Page.navigate", { url });
    await loadDone;
    // Wait for mock app bootstrap (rail visible).
    await cdp.eval(`(async () => {
      for (let i = 0; i < 100; i++) {
        if (document.querySelector(".rail")) return true;
        await new Promise((r) => setTimeout(r, 50));
      }
      throw new Error("App did not bootstrap within 5 seconds");
    })()`);

    const fixtureNames = opts.fixture === "ALL" ? ["F1", "F2", "F3"] : [opts.fixture];
    const results = [];
    for (const fname of fixtureNames) {
      const fixture = buildFixture(fname);
      for (const mode of ["item-drag", "point-drag"]) {
        if (!opts.json) {
          process.stderr.write(`Running ${fixture.name} ${mode} (${opts.warmup} warmup + ${opts.runs} measured)...\n`);
        }
        results.push(await benchmarkScenario(cdp, fixture, mode, opts));
      }
    }

    const report = {
      date: new Date().toISOString(),
      platform: `${process.platform} ${process.arch}`,
      cpu: os.cpus()[0]?.model || "unknown",
      cpuCount: os.cpus().length,
      ramGb: Number((os.totalmem() / (1024 ** 3)).toFixed(1)),
      node: process.version,
      browser: versionInfo.product || "unknown",
      viewport: "1366x768",
      cpuThrottle: opts.cpuThrottle,
      runs: opts.runs,
      warmup: opts.warmup,
      steps: opts.steps,
      results,
    };

    if (opts.json) {
      console.log(JSON.stringify(report, null, 2));
    } else {
      console.log(`Environment: ${report.platform}, ${report.cpu} (${report.cpuCount} cores), ${report.ramGb} GB RAM`);
      console.log(`Browser: ${report.browser}, viewport ${report.viewport}, CPU throttle ${report.cpuThrottle}x, Node ${report.node}`);
      console.log("");
      console.log(formatTable(results));
    }
  } finally {
    if (cdp) cdp.close();
    if (proc) {
      proc.kill("SIGTERM");
      await sleep(150);
      if (proc.exitCode === null) proc.kill("SIGKILL");
    }
    server.close();
    rmSync(userDataDir, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err instanceof Error ? err.stack || err.message : String(err));
  process.exit(1);
});
