// Copies the finished packages into one folder, under names without a version.
// That way, links to the newest version never change. Usage:
// collect-packages.mjs FOLDER
import { copyFileSync, existsSync, mkdirSync, readdirSync } from "node:fs";
import { join } from "node:path";

const BUNDLES = "src-tauri/target/release/bundle";
const PACKAGES =
  process.platform === "win32"
    ? [["nsis", "-setup.exe", "Chompy-Windows.exe"]]
    : [
        ["appimage", ".AppImage", "Chompy-Linux.AppImage"],
        ["deb", ".deb", "Chompy-Debian.deb"],
        ["rpm", ".rpm", "Chompy-Fedora.rpm"],
      ];

const target = process.argv[2];
mkdirSync(target, { recursive: true });
for (const [kind, ending, name] of PACKAGES) {
  const folder = join(BUNDLES, kind);
  const files = readdirSync(folder).filter((file) => file.endsWith(ending));
  if (files.length !== 1) throw new Error(`Expected one ${ending}, found ${files.length}`);
  const file = join(folder, files[0]);
  copyFileSync(file, join(target, name));
  if (existsSync(`${file}.sig`)) copyFileSync(`${file}.sig`, join(target, `${name}.sig`));
}
