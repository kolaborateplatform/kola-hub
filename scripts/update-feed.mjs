// Writes the signed update list for a release:
//   node scripts/update-feed.mjs <version> <folder of release files> <download address> <notes file>
// Needs KH_UPDATE_SIGNING_KEY (PEM) and KH_UPDATE_PUBLIC_KEY (base64), and writes update.json into the folder.
import { createHash, createPrivateKey, createPublicKey, sign } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const PUBLIC_KEY_BYTES = 32;
/** The name of each kind of computer in the list, and the release file it downloads. */
const PLATFORMS = {
  // The small installer: a computer that is updating already has the web view.
  "windows-x64": (name) => name.endsWith("_x64-setup.exe"),
  "macos-arm64": (name) => name.endsWith("_aarch64.dmg"),
};

const [version, folder, base, notesFile] = process.argv.slice(2);
function stop(message) {
  console.error(message);
  process.exit(1);
}
if (!/^\d+\.\d+\.\d+$/.test(version ?? "") || !folder || !base?.startsWith("https://") || !notesFile) {
  stop("Usage: node scripts/update-feed.mjs <x.y.z> <folder> <https download address> <notes file>");
}
const privatePem = process.env.KH_UPDATE_SIGNING_KEY;
const expected = process.env.KH_UPDATE_PUBLIC_KEY?.trim();
if (!privatePem || !expected) stop("KH_UPDATE_SIGNING_KEY and KH_UPDATE_PUBLIC_KEY must both be set.");

const key = createPrivateKey(privatePem);
const actual = createPublicKey(key).export({ type: "spki", format: "der" }).subarray(-PUBLIC_KEY_BYTES);
if (actual.toString("base64") !== expected) {
  stop("The signing key does not match the public key built into the app.");
}

const names = readdirSync(folder);
const files = {};
for (const [platform, wanted] of Object.entries(PLATFORMS)) {
  const found = names.filter(wanted);
  if (found.length !== 1) stop(`Expected one file for ${platform}, found ${found.length}.`);
  const bytes = readFileSync(join(folder, found[0]));
  files[platform] = {
    url: `${base.replace(/\/$/, "")}/${encodeURIComponent(found[0])}`,
    sha256: createHash("sha256").update(bytes).digest("hex"),
    size: bytes.length,
  };
}

const notes = readFileSync(notesFile, "utf8").trim();
const payload = JSON.stringify({ product: "kola-hub", version, notes, files });
const signature = sign(null, Buffer.from(payload), key).toString("base64");
writeFileSync(join(folder, "update.json"), `${JSON.stringify({ payload, signature })}\n`);
console.log(`Signed the update list for ${version}.`);
