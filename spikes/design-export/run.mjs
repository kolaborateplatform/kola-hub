// Spike: does a design export to PNG and to an exact size PDF under the app's content policy?
// Run: node spikes/design-export/run.mjs <path to a Chromium browser>
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, existsSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";

const browser = process.argv[2];
const csp = JSON.parse(readFileSync("crates/kh-app/tauri.conf.json", "utf8")).app.security.csp;
const font = readFileSync("node_modules/@fontsource/poppins/files/poppins-latin-600-normal.woff2").toString("base64");
const page = readFileSync("spikes/design-export/page.js", "utf8").replace("__FONT__", font);
const POINTS_PER_MM = 72 / 25.4;
const PAGES = [
  { name: "A5 upright", w: 148, h: 210, count: 1 },
  { name: "A4 sideways, 3 certificates", w: 297, h: 210, count: 3 },
  { name: "A3 upright", w: 297, h: 420, count: 1 },
];

const server = createServer((req, res) => {
  const url = new URL(req.url, "http://localhost");
  if (url.pathname === "/page.js") return res.writeHead(200, { "content-type": "text/javascript" }).end(page);
  const size = PAGES[Number(url.searchParams.get("size") ?? 0)];
  // The page size sheet is a file because the policy refuses inline styles.
  if (url.pathname === "/page.css") {
    const css = `@page{size:${size.w}mm ${size.h}mm;margin:0}body{margin:0}` +
      `.sheet{width:${size.w}mm;height:${size.h}mm;break-after:page;overflow:hidden}.sheet img{width:100%;height:100%;display:block}`;
    return res.writeHead(200, { "content-type": "text/css" }).end(css);
  }
  const query = url.search.replaceAll("&", "&amp;");
  res.writeHead(200, { "content-type": "text/html", "content-security-policy": csp });
  res.end(`<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="/page.css${query}"><body><script src="/page.js"></script>`);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const base = `http://127.0.0.1:${server.address().port}/`;

const profile = mkdtempSync(join(tmpdir(), "kh-spike-"));
const child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "about:blank"]);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const portFile = join(profile, "DevToolsActivePort");
for (let i = 0; i < 300 && !existsSync(portFile); i++) await sleep(100);
await sleep(200);
const port = readFileSync(portFile, "utf8").split("\n")[0].trim();
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const socket = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((done, fail) => { socket.onopen = done; socket.onerror = fail; });
let nextId = 0;
const waiting = new Map();
socket.onmessage = (message) => {
  const data = JSON.parse(message.data);
  waiting.get(data.id)?.(data);
  waiting.delete(data.id);
};
const send = (method, params = {}) => new Promise((done, fail) => {
  const id = ++nextId;
  waiting.set(id, (d) => (d.error ? fail(new Error(`${method}: ${d.error.message}`)) : done(d.result)));
  socket.send(JSON.stringify({ id, method, params }));
});
const evaluate = async (expression) => {
  const out = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (out.exceptionDetails) throw new Error(JSON.stringify(out.exceptionDetails).slice(0, 400));
  return out.result.value;
};
const open = async (query) => {
  await send("Page.navigate", { url: base + query });
  for (let i = 0; i < 200; i++) {
    await sleep(100);
    const ready = await evaluate(`location.search === ${JSON.stringify(query)} && typeof window.spike === "object"`).catch(() => false);
    if (ready) return;
  }
  throw new Error("page did not load");
};

let failed = 0;
const check = (label, ok, detail = "") => {
  if (!ok) failed++;
  console.log(`${ok ? "PASS" : "FAIL"} ${label} ${detail}`);
};
console.log((await send("Browser.getVersion")).product);
await open("?size=0");
const font1 = await evaluate("spike.fontApplied()");
check("embedded font used on the first draw", font1.applied, JSON.stringify(font1));
check("embedded picture drawn", await evaluate("spike.pictureDrawn()"));
for (const [name, w, h] of [["A5", 1748, 2480], ["A4", 2480, 3508], ["A3", 3508, 4961]]) {
  const png = await evaluate(`spike.png(${w}, ${h})`);
  check(`PNG ${name} ${w}x${h}`, png.bytes > 0, `${Math.round(png.bytes / 1024)} KB in ${png.ms} ms`);
}
for (const [index, size] of PAGES.entries()) {
  await open(`?size=${index}`);
  await evaluate(`spike.sheets(${size.count}, ${size.w}, ${size.h})`);
  const pdf = Buffer.from((await send("Page.printToPDF", { preferCSSPageSize: true, printBackground: true })).data, "base64").toString("latin1");
  mkdirSync("spikes/design-export/out", { recursive: true });
  writeFileSync(`spikes/design-export/out/page-${index}.pdf`, pdf, "latin1");
  const boxes = [...pdf.matchAll(/\/MediaBox\s*\[\s*0 0 ([\d.]+) ([\d.]+)\s*\]/g)].map((m) => [Number(m[1]), Number(m[2])]);
  const close = (a, mm) => Math.abs(a - mm * POINTS_PER_MM) < 1.5;
  check(`PDF ${size.name}`, boxes.length === size.count && boxes.every(([w, h]) => close(w, size.w) && close(h, size.h)),
    `pages=${boxes.length} first=${boxes[0]?.join("x")}pt want ${(size.w * POINTS_PER_MM).toFixed(1)}x${(size.h * POINTS_PER_MM).toFixed(1)} bytes=${pdf.length}`);
}
const blocked = await evaluate("spike.blocked");
check("nothing refused by the content policy", blocked.length === 0, blocked.join(", "));
child.kill();
server.close();
process.exit(failed ? 1 : 0);
