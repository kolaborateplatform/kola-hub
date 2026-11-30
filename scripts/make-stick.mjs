// Lays out a USB stick from a release folder that is already downloaded. No network.
//   node scripts/make-stick.mjs <release folder> <stick folder> --public-key <base64> [--helper "<text>"] [--lang en]
//   node scripts/make-stick.mjs --check <stick folder> --public-key <base64>
import { createHash, createPublicKey, verify } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const PUBLIC_KEY_BYTES = 32;
/** The fixed start of an Ed25519 public key in DER form. */
const SPKI_PREFIX = Buffer.from("302a300506032b6570032100", "hex");
const PRODUCT = "kola-hub";
const MARKER = ".kola-hub-stick.json";
const MAX_HELPER_CHARS = 2_000;
const MAX_FEED_BYTES = 1 << 20;
const TEMP_SUFFIX = ".kh-tmp";
/** Folders a computer adds to any stick by itself. They are left alone and not reported. */
const SYSTEM_ENTRIES = new Set(["System Volume Information", "$RECYCLE.BIN", "FOUND.000"]);
const isSystemEntry = (name) => name.startsWith(".") || SYSTEM_ENTRIES.has(name);
const HERE = dirname(fileURLToPath(import.meta.url));
const STICK_SOURCE = join(HERE, "..", "stick");
/** Invented examples. Data files live with the test data, where the commit check allows them. */
const PRACTICE_SOURCE = join(HERE, "..", "tests", "fixtures", "practice");

const OFFLINE_INSTALLER = "2 Install Kola Hub.exe";
const SMALL_INSTALLER = (name) => name.endsWith("_x64-setup.exe");
const OFFLINE_NAME = (name) => name.endsWith(".exe") && /offline/i.test(name);
const MAC_IMAGE = (name) => name.endsWith(".dmg");

export class StickError extends Error {}
const fail = (message) => {
  throw new StickError(message);
};

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

export function escapeHtml(text) {
  return String(text).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
}

/** Checks the signed list and returns what it says. */
export function openFeed(feedBytes, publicKeyBase64) {
  const raw = Buffer.from(publicKeyBase64 ?? "", "base64");
  if (raw.length !== PUBLIC_KEY_BYTES) fail("The public key is not the right length.");
  if (feedBytes.length > MAX_FEED_BYTES) fail("The update list is too big to trust.");
  const key = createPublicKey({ key: Buffer.concat([SPKI_PREFIX, raw]), format: "der", type: "spki" });
  let envelope;
  try {
    envelope = JSON.parse(feedBytes.toString("utf8"));
  } catch {
    fail("The update list is damaged.");
  }
  if (typeof envelope?.payload !== "string" || typeof envelope?.signature !== "string") fail("The update list is damaged.");
  const signed = verify(null, Buffer.from(envelope.payload), key, Buffer.from(envelope.signature, "base64"));
  if (!signed) fail("The update list is not signed by Kola Hub. Do not use this release.");
  let payload;
  try {
    payload = JSON.parse(envelope.payload);
  } catch {
    fail("The update list is damaged.");
  }
  if (payload?.product !== PRODUCT || typeof payload.files !== "object" || payload.files === null) {
    fail("The update list is not for Kola Hub.");
  }
  const files = Object.values(payload.files).map((f) => {
    const name = decodeURIComponent(basename(new URL(String(f.url)).pathname));
    if (!/^[\w][\w .()-]*$/.test(name) || !/^[0-9a-f]{64}$/i.test(f.sha256) || !Number.isInteger(f.size)) {
      fail("The update list has a bad entry.");
    }
    return { name, sha256: f.sha256.toLowerCase(), size: f.size };
  });
  return { version: payload.version, files };
}

function readChecked(path, expected, what) {
  if (!existsSync(path)) fail(`${what} is missing.`);
  const bytes = readFileSync(path);
  if (bytes.length !== expected.size) fail(`${what} is the wrong size, so it is damaged or cut short.`);
  if (sha256(bytes) !== expected.sha256) fail(`${what} is damaged: its fingerprint does not match.`);
  return bytes;
}

function parseSums(text) {
  const sums = new Map();
  for (const line of text.split(/\r?\n/)) {
    const m = /^([0-9a-fA-F]{64}) [ *](.+)$/.exec(line.trim());
    if (m) sums.set(m[2], m[1].toLowerCase());
  }
  return sums;
}

/** Verifies the release folder before anything is written. */
export function readRelease(folder, publicKey) {
  if (!existsSync(folder) || !statSync(folder).isDirectory()) fail("The release folder was not found.");
  const names = readdirSync(folder);
  const feedPath = join(folder, "update.json");
  if (!existsSync(feedPath)) fail("The release folder has no update.json.");
  const feedBytes = readFileSync(feedPath);
  const feed = openFeed(feedBytes, publicKey);
  const sums = parseSums(existsSync(join(folder, "SHA256SUMS")) ? readFileSync(join(folder, "SHA256SUMS"), "utf8") : fail("The release folder has no SHA256SUMS."));
  const verified = new Map();
  for (const entry of feed.files) {
    readChecked(join(folder, entry.name), entry, entry.name);
    verified.set(entry.name, entry);
  }
  const pick = (test, what) => {
    const found = names.filter(test);
    if (found.length !== 1) fail(`Expected one ${what} in the release folder, found ${found.length}.`);
    return found[0];
  };
  const offline = pick(OFFLINE_NAME, "offline installer");
  const mac = pick(MAC_IMAGE, "Mac disk image");
  pick(SMALL_INSTALLER, "small Windows installer");
  for (const name of [offline, mac, ...verified.keys()]) {
    const bytes = readFileSync(join(folder, name));
    if (!sums.has(name)) fail(`${name} is not listed in SHA256SUMS.`);
    if (sums.get(name) !== sha256(bytes)) fail(`${name} does not match SHA256SUMS.`);
    if (!verified.has(name)) verified.set(name, { name, sha256: sha256(bytes), size: bytes.length });
  }
  return { feedBytes, offline, mac, feed, verified };
}

function loadText(lang) {
  if (!/^[a-z]{2,3}(-[A-Za-z]+)?$/.test(lang)) fail("That language name is not valid.");
  const path = join(STICK_SOURCE, `text.${lang}.json`);
  if (!existsSync(path)) fail(`There is no ${lang} text yet.`);
  return JSON.parse(readFileSync(path, "utf8"));
}

export function renderPage(template, text, helper) {
  const values = { ...text, helper: helper || text.helperNone };
  return template.replace(/\{\{(\w+)\}\}/g, (_, key) => escapeHtml(values[key] ?? ""));
}

function writeVerified(target, bytes) {
  mkdirSync(dirname(target), { recursive: true });
  const temp = target + TEMP_SUFFIX;
  writeFileSync(temp, bytes);
  renameSync(temp, target);
  if (sha256(readFileSync(target)) !== sha256(bytes)) fail(`Copying ${basename(target)} went wrong. Try another stick.`);
}

function listAll(dir, base = "") {
  return readdirSync(dir, { withFileTypes: true })
    .filter((e) => !isSystemEntry(e.name))
    .flatMap((e) => (e.isDirectory() ? listAll(join(dir, e.name), `${base}${e.name}/`) : [`${base}${e.name}`]));
}

/** A path from a stick's own list is only used when it stays on the stick. */
function isInside(path) {
  return path.split(/[\\/]/).every((part) => part !== "" && part !== "." && part !== "..") && !/^[A-Za-z]:/.test(path);
}

function readMarker(stickFolder) {
  try {
    const marker = JSON.parse(readFileSync(join(stickFolder, MARKER), "utf8"));
    const listed = marker?.files && typeof marker.files === "object" ? Object.keys(marker.files) : null;
    if (marker?.tool === "make-stick" && listed?.every(isInside)) return marker;
  } catch {
    /* handled by the caller */
  }
  return null;
}

export function makeStick(releaseFolder, stickFolder, { publicKey, helper = "", lang = "en" }) {
  if (helper.length > MAX_HELPER_CHARS) fail("The helper text is too long.");
  const release = readRelease(releaseFolder, publicKey);
  const text = loadText(lang);
  const used = existsSync(stickFolder) && readdirSync(stickFolder).some((name) => name === MARKER || !isSystemEntry(name));
  const old = used ? readMarker(stickFolder) : {};
  if (old === null) fail("That folder is not empty and was not made by this tool. Use an empty stick.");
  const oldFiles = old.files ?? {};

  const planned = new Map();
  const add = (path, bytes) => planned.set(path, bytes);
  const read = (name) => readFileSync(join(releaseFolder, name));
  add(OFFLINE_INSTALLER, read(release.offline));
  add(`For Mac/${release.mac}`, read(release.mac));
  add("update/update.json", release.feedBytes);
  for (const entry of release.feed.files) add(`update/${entry.name}`, read(entry.name));
  add("who-helps.txt", Buffer.from(helper ? `${helper}\n` : `${text.helperNone}\n`));
  const page = (file) => Buffer.from(renderPage(readFileSync(join(STICK_SOURCE, file), "utf8"), text, helper));
  add("1 START HERE.html", page("start-here.html"));
  add("Help and guides/Printable card.html", page("card.html"));
  for (const name of readdirSync(PRACTICE_SOURCE)) {
    add(`Practice files/${name}`, readFileSync(join(PRACTICE_SOURCE, name)));
  }

  for (const path of planned.keys()) {
    if (existsSync(join(stickFolder, path)) && !(path in oldFiles)) fail(`${path} is already on the stick and is not ours. Nothing was changed.`);
  }
  mkdirSync(stickFolder, { recursive: true });
  const written = {};
  for (const [path, bytes] of planned) {
    writeVerified(join(stickFolder, path), bytes);
    written[path] = { sha256: sha256(bytes), size: bytes.length };
  }
  for (const path of Object.keys(oldFiles)) {
    // Only a file that is still exactly what this tool wrote is removed.
    const target = join(stickFolder, path);
    if (!planned.has(path) && existsSync(target) && sha256(readFileSync(target)) === oldFiles[path].sha256) {
      rmSync(target);
    }
  }
  writeFileSync(join(stickFolder, MARKER), `${JSON.stringify({ tool: "make-stick", version: release.feed.version, files: written }, null, 2)}\n`);
  return { version: release.feed.version, files: Object.keys(written).length };
}

/** Returns a list of plain sentences, empty when the stick is fine. */
export function checkStick(stickFolder, publicKey) {
  const problems = [];
  if (!existsSync(stickFolder)) return ["The stick folder was not found."];
  const marker = readMarker(stickFolder);
  if (!marker) return ["This is not a Kola Hub stick, or its list of files is missing."];
  try {
    const feedPath = join(stickFolder, "update/update.json");
    if (!existsSync(feedPath)) problems.push("The update list is missing.");
    else {
      const feed = openFeed(readFileSync(feedPath), publicKey);
      for (const entry of feed.files) {
        try {
          readChecked(join(stickFolder, "update", entry.name), entry, `update/${entry.name}`);
        } catch (e) {
          problems.push(e.message);
        }
      }
    }
  } catch (e) {
    problems.push(e.message);
  }
  for (const [path, expected] of Object.entries(marker.files)) {
    try {
      readChecked(join(stickFolder, path), expected, path);
    } catch (e) {
      problems.push(e.message);
    }
  }
  const known = new Set([MARKER, ...Object.keys(marker.files)]);
  for (const path of listAll(stickFolder)) {
    if (!known.has(path)) problems.push(`${path} is on the stick but was not put there by Kola Hub.`);
  }
  return [...new Set(problems)];
}

function main(argv) {
  const args = [];
  const opts = {};
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--check") opts.check = true;
    else if (argv[i].startsWith("--")) opts[argv[i].slice(2)] = argv[++i];
    else args.push(argv[i]);
  }
  try {
    if (!opts["public-key"]) fail("Give the public key with --public-key <base64>.");
    if (opts.check) {
      if (args.length !== 1) fail("Usage: --check <stick folder> --public-key <base64>");
      const problems = checkStick(args[0], opts["public-key"]);
      if (problems.length) {
        console.error(`This stick has problems:\n- ${problems.join("\n- ")}\nMake the stick again.`);
        return 1;
      }
      console.log("This stick is fine.");
      return 0;
    }
    if (args.length !== 2) fail('Usage: node scripts/make-stick.mjs <release folder> <stick folder> --public-key <base64> [--helper "<text>"]');
    const done = makeStick(args[0], args[1], { publicKey: opts["public-key"], helper: opts.helper ?? "", lang: opts.lang ?? "en" });
    console.log(`The stick is ready: Kola Hub ${done.version}, ${done.files} files, all checked.`);
    return 0;
  } catch (e) {
    if (!(e instanceof StickError)) throw e;
    console.error(e.message);
    return 1;
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) process.exitCode = main(process.argv.slice(2));
