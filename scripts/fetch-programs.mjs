// Fetches the programs that are packed into the finished app: a JavaScript
// runtime, and mpv on Windows. Versions are fixed, and the checksums make sure
// that nobody has changed the files since.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const TARGET = join(dirname(fileURLToPath(import.meta.url)), "../src-tauri/programs");

async function download(address, sum, file) {
  const answer = await fetch(address);
  if (!answer.ok) throw new Error(`${address}: ${answer.status}`);
  const content = Buffer.from(await answer.arrayBuffer());
  const actual = createHash("sha256").update(content).digest("hex");
  if (actual !== sum) throw new Error(`${address}: unexpected checksum ${actual}`);
  writeFileSync(file, content);
  console.log(`Fetched ${file}`);
}

mkdirSync(TARGET, { recursive: true });
if (process.platform === "win32") {
  await download(
    "https://github.com/quickjs-ng/quickjs/releases/download/v0.18.0/qjs-windows-x86_64.exe",
    "ff03398d74ea6e6bd3a8e58058f7003225abcac229d7d57775b7aaae812a49c7",
    join(TARGET, "qjs.exe"),
  );

  const folder = join(TARGET, "mpv");
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder);
  await download(
    "https://github.com/mpv-player/mpv/releases/download/v0.41.0/mpv-v0.41.0-x86_64-w64-mingw32.zip",
    "a49811c0752c108b8260636f9c6f6fcb97406641c98b30f1e7b500dfb20177de",
    join(folder, "outer.zip"),
  );
  // The release is an archive inside of an archive. The tar of Windows reads both.
  const tar = join(process.env.SystemRoot, "System32", "tar.exe");
  execFileSync(tar, ["-xf", "outer.zip"], { cwd: folder });
  rmSync(join(folder, "outer.zip"));
  const [inner] = readdirSync(folder).filter((name) => name.endsWith(".zip"));
  execFileSync(tar, ["-xf", inner], { cwd: folder });
  rmSync(join(folder, inner));
} else {
  // Built here, because packing an AppImage damages the static official program.
  const folder = join(TARGET, "../target/quickjs");
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  await download(
    "https://codeload.github.com/quickjs-ng/quickjs/tar.gz/refs/tags/v0.18.0",
    "28bcd89aa3683fd2a946537e5ce3f11cc46b5cbf3383c7561aaef3df5ff9f1dd",
    join(folder, "source.tar.gz"),
  );
  const run = (program, ...options) =>
    execFileSync(program, options, { cwd: folder, stdio: ["ignore", "ignore", "inherit"] });
  run("tar", "-xzf", "source.tar.gz", "--strip-components=1");
  run("cmake", "-B", "build", "-DCMAKE_BUILD_TYPE=Release");
  run("cmake", "--build", "build", "--target", "qjs_exe", "--parallel");
  run("strip", "build/qjs");
  copyFileSync(join(folder, "build/qjs"), join(TARGET, "qjs"));
}
