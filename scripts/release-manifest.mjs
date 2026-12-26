// Writes latest.json, which tells installed copies of the app about a new
// version. Usage: release-manifest.mjs FOLDER REPOSITORY TAG
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [folder, repository, tag] = process.argv.slice(2);
const KINDS = [
  [/-setup\.exe$/, ["windows-x86_64-nsis", "windows-x86_64"]],
  [/\.AppImage$/, ["linux-x86_64-appimage", "linux-x86_64"]],
  [/\.deb$/, ["linux-x86_64-deb"]],
  [/\.rpm$/, ["linux-x86_64-rpm"]],
];

const platforms = {};
for (const [pattern, names] of KINDS) {
  const files = readdirSync(folder).filter((file) => pattern.test(file));
  if (files.length !== 1)
    throw new Error(`Expected one file for ${pattern}, found ${files.length}`);
  const [file] = files;
  const entry = {
    url: `https://github.com/${repository}/releases/download/${tag}/${encodeURIComponent(file)}`,
    signature: readFileSync(join(folder, `${file}.sig`), "utf8"),
  };
  for (const name of names) platforms[name] = entry;
}

const manifest = { version: tag.replace(/^v/, ""), pub_date: new Date().toISOString(), platforms };
writeFileSync(join(folder, "latest.json"), JSON.stringify(manifest, null, 2));
