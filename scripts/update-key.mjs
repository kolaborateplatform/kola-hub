// Makes the release key that signs the update list and stores it in the repository settings.
// Run once, by a maintainer: node scripts/update-key.mjs <owner/repo> <feed address> <backup file>
// The private key is never printed. Keep the backup file somewhere safe: installed copies only
// trust this key, and the repository cannot show a secret again.
import { execFileSync } from "node:child_process";
import { generateKeyPairSync } from "node:crypto";
import { existsSync, writeFileSync } from "node:fs";

const SECRET = "KH_UPDATE_SIGNING_KEY";
const PUBLIC_KEY_BYTES = 32;

const [repo, feed, backup] = process.argv.slice(2);
function stop(message) {
  console.error(message);
  process.exit(1);
}
if (!repo || !feed?.startsWith("https://") || !backup) {
  stop("Usage: node scripts/update-key.mjs <owner/repo> <https feed address> <backup file>");
}
if (existsSync(backup)) stop(`${backup} already exists. Choose another backup file.`);

const gh = (args, input) => execFileSync("gh", [...args, "--repo", repo], { input, encoding: "utf8" });
const secrets = gh(["secret", "list"]);
if (secrets.split("\n").some((line) => line.startsWith(SECRET))) {
  stop(`${SECRET} already exists. Replacing it would stop installed copies from updating.`);
}

const { privateKey, publicKey } = generateKeyPairSync("ed25519");
const privatePem = privateKey.export({ type: "pkcs8", format: "pem" });
const publicRaw = publicKey.export({ type: "spki", format: "der" }).subarray(-PUBLIC_KEY_BYTES);

// The backup is written first, so a key that reaches the repository is never one nobody holds.
writeFileSync(backup, privatePem, { mode: 0o600, flag: "wx" });
gh(["secret", "set", SECRET], privatePem);
gh(["variable", "set", "KH_UPDATE_PUBLIC_KEY", "--body", publicRaw.toString("base64")]);
gh(["variable", "set", "KH_UPDATE_FEED", "--body", feed]);

console.log("Stored the signing key as a repository secret, with its public half and the feed address.");
console.log(`Move ${backup} into a password manager, then delete the file.`);
