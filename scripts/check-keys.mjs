// Checks that the three entries for signing belong together, without printing
// them. Finding a mistake here takes a minute, a whole build takes fifteen.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

function stop(message) {
  console.log(`::error::${message}`);
  process.exit(1);
}

/** Key files and signatures are encoded twice. The second line holds the content. */
function decode(text, comment) {
  const lines = Buffer.from(text.trim(), "base64").toString().split("\n");
  if (!lines[0].startsWith("untrusted comment:") || !lines[0].includes(comment)) return null;
  return Buffer.from(lines[1], "base64");
}

const { UPDATE_PUBLIC_KEY: publicKey = "", TAURI_SIGNING_PRIVATE_KEY: privateKey = "" } =
  process.env;

const key = decode(publicKey, "public key");
if (!key) stop("The variable UPDATE_PUBLIC_KEY does not hold the content of chompy.key.pub.");
if (!decode(privateKey, "secret key")) {
  stop("The secret TAURI_SIGNING_PRIVATE_KEY does not hold the content of chompy.key.");
}

const file = join(mkdtempSync(join(tmpdir(), "keys-")), "test");
writeFileSync(file, "test");
try {
  execFileSync("npx", ["tauri", "signer", "sign", file], { stdio: "ignore", timeout: 60_000 });
} catch {
  stop("The secret TAURI_SIGNING_PRIVATE_KEY_PASSWORD does not fit the private key.");
}

// Bytes 2 to 10 name the key.
const signature = decode(readFileSync(`${file}.sig`, "utf8"), "signature");
if (!signature?.subarray(2, 10).equals(key.subarray(2, 10))) {
  stop("The public key does not belong to the private key.");
}
console.log("All three entries belong together.");
