import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { mkdtempSync, readFileSync, writeFileSync, existsSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { checkStick, makeStick, StickError } from "./make-stick.mjs";

const sha = (b) => createHash("sha256").update(b).digest("hex");
const tmp = () => mkdtempSync(join(tmpdir(), "kh-stick-"));

function keys() {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  return { privateKey, pub: publicKey.export({ type: "spki", format: "der" }).subarray(-32).toString("base64") };
}

function release({ privateKey }, { badSums = false, badSig = false } = {}) {
  const dir = tmp();
  const files = {
    "Kola Hub_0.1.0_x64-setup.exe": Buffer.from("small installer"),
    "Kola Hub_0.1.0_x64_offline-setup.exe": Buffer.from("offline installer"),
    "Kola Hub_0.1.0_aarch64.dmg": Buffer.from("mac image"),
  };
  for (const [n, b] of Object.entries(files)) writeFileSync(join(dir, n), b);
  const entry = (n) => ({ url: `https://example.invalid/${encodeURIComponent(n)}`, sha256: sha(files[n]), size: files[n].length });
  const payload = JSON.stringify({
    product: "kola-hub",
    version: "0.1.0",
    notes: "x",
    files: { "windows-x64": entry("Kola Hub_0.1.0_x64-setup.exe"), "macos-arm64": entry("Kola Hub_0.1.0_aarch64.dmg") },
  });
  const sig = sign(null, Buffer.from(badSig ? payload + " " : payload), privateKey).toString("base64");
  writeFileSync(join(dir, "update.json"), JSON.stringify({ payload, signature: sig }));
  const sums = Object.entries(files).map(([n, b]) => `${badSums && n.includes("offline") ? "0".repeat(64) : sha(b)}  ${n}`);
  writeFileSync(join(dir, "SHA256SUMS"), sums.join("\n") + "\n");
  return dir;
}

test("a good release makes a stick that checks clean", () => {
  const k = keys();
  const out = join(tmp(), "stick");
  makeStick(release(k), out, { publicKey: k.pub, helper: "Ask Sam, 555 0100" });
  assert.equal(readFileSync(join(out, "2 Install Kola Hub.exe"), "utf8"), "offline installer");
  assert.ok(existsSync(join(out, "update/Kola Hub_0.1.0_x64-setup.exe")));
  assert.ok(readFileSync(join(out, "1 START HERE.html"), "utf8").includes("Ask Sam, 555 0100"));
  assert.deepEqual(checkStick(out, k.pub), []);
});

test("a bad signature is refused before anything is written", () => {
  const k = keys();
  const out = join(tmp(), "stick");
  assert.throws(() => makeStick(release(k, { badSig: true }), out, { publicKey: k.pub }), StickError);
  assert.equal(existsSync(out), false);
});

test("a wrong hash is refused", () => {
  const k = keys();
  assert.throws(() => makeStick(release(k, { badSums: true }), join(tmp(), "s"), { publicKey: k.pub }), /SHA256SUMS/);
});

test("a non empty folder is refused and left alone", () => {
  const k = keys();
  const out = tmp();
  writeFileSync(join(out, "mine.txt"), "keep");
  assert.throws(() => makeStick(release(k), out, { publicKey: k.pub }), /not empty/);
  assert.equal(readFileSync(join(out, "mine.txt"), "utf8"), "keep");
});

test("running again over its own stick works but keeps other files", () => {
  const k = keys();
  const out = join(tmp(), "stick");
  const rel = release(k);
  makeStick(rel, out, { publicKey: k.pub });
  writeFileSync(join(out, "mine.txt"), "keep");
  makeStick(rel, out, { publicKey: k.pub, helper: "New helper" });
  assert.equal(readFileSync(join(out, "mine.txt"), "utf8"), "keep");
  assert.ok(readFileSync(join(out, "who-helps.txt"), "utf8").includes("New helper"));
});

test("a foreign file at a path the tool wants is refused", () => {
  const k = keys();
  const out = join(tmp(), "stick");
  const rel = release(k);
  makeStick(rel, out, { publicKey: k.pub });
  mkdirSync(join(out, "x"));
  writeFileSync(join(out, "x/y"), "1");
  const marker = JSON.parse(readFileSync(join(out, ".kola-hub-stick.json"), "utf8"));
  delete marker.files["who-helps.txt"];
  writeFileSync(join(out, ".kola-hub-stick.json"), JSON.stringify(marker));
  assert.throws(() => makeStick(rel, out, { publicKey: k.pub }), /not ours/);
});

test("check finds damage in plain words", () => {
  const k = keys();
  const out = join(tmp(), "stick");
  makeStick(release(k), out, { publicKey: k.pub });
  writeFileSync(join(out, "2 Install Kola Hub.exe"), "offline installer!");
  const problems = checkStick(out, k.pub);
  assert.equal(problems.length, 1);
  assert.match(problems[0], /Install Kola Hub/);
});

test("helper text is escaped in the pages", () => {
  const k = keys();
  const out = join(tmp(), "stick");
  makeStick(release(k), out, { publicKey: k.pub, helper: '<script>alert("x")</script>' });
  for (const page of ["1 START HERE.html", "Help and guides/Printable card.html"]) {
    const html = readFileSync(join(out, page), "utf8");
    assert.ok(!html.includes("<script>"));
    assert.ok(html.includes("&lt;script&gt;"));
  }
});

test("folders a computer adds to a stick are ignored", () => {
  const k = keys();
  const out = join(tmp(), "stick");
  mkdirSync(join(out, "System Volume Information"), { recursive: true });
  writeFileSync(join(out, ".DS_Store"), "x");
  makeStick(release(k), out, { publicKey: k.pub });
  writeFileSync(join(out, "System Volume Information", "IndexerVolumeGuid"), "x");
  assert.deepEqual(checkStick(out, k.pub), []);
});

test("a stick list that points outside the stick deletes nothing", () => {
  const k = keys();
  const root = tmp();
  const out = join(root, "stick");
  const outside = join(root, "keep.txt");
  writeFileSync(outside, "mine");
  makeStick(release(k), out, { publicKey: k.pub });
  const markerPath = join(out, ".kola-hub-stick.json");
  const marker = JSON.parse(readFileSync(markerPath, "utf8"));
  marker.files["../keep.txt"] = { sha256: sha(Buffer.from("mine")), size: 4 };
  writeFileSync(markerPath, JSON.stringify(marker));
  assert.throws(() => makeStick(release(k), out, { publicKey: k.pub }), StickError);
  assert.equal(readFileSync(outside, "utf8"), "mine");
});
