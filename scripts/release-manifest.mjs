// Writes latest.json, which tells installed copies of the app about a new
// version. Usage: release-manifest.mjs FOLDER REPOSITORY TAG
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [folder, repository, tag] = process.argv.slice(2);
const PACKAGES = {
  "Chompy-Windows.exe": ["windows-x86_64-nsis", "windows-x86_64"],
  "Chompy-Linux.AppImage": ["linux-x86_64-appimage", "linux-x86_64"],
  "Chompy-Debian.deb": ["linux-x86_64-deb"],
  "Chompy-Fedora.rpm": ["linux-x86_64-rpm"],
  "Chompy-Arch.pkg.tar.zst": ["linux-x86_64-pacman"],
};

const platforms = {};
for (const [file, names] of Object.entries(PACKAGES)) {
  if (!existsSync(join(folder, file))) throw new Error(`${file} is missing`);
  const entry = {
    url: `https://github.com/${repository}/releases/download/${tag}/${file}`,
    signature: readFileSync(join(folder, `${file}.sig`), "utf8"),
  };
  for (const name of names) platforms[name] = entry;
}

const manifest = { version: tag.replace(/^v/, ""), pub_date: new Date().toISOString(), platforms };
writeFileSync(join(folder, "latest.json"), JSON.stringify(manifest, null, 2));
