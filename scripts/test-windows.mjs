// Installs the packed app on Windows, plays a video in it and lets it update
// itself. Run on a throwaway machine: test-windows.mjs OLD_SETUP NEW_SETUP
import { execFileSync, spawn } from "node:child_process";
import { createReadStream, existsSync, mkdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { basename, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [oldSetup, newSetup] = process.argv.slice(2);
const APP = join(process.env.LOCALAPPDATA, "Chompy");
const SCREENSHOTS = "screenshots";
mkdirSync(SCREENSHOTS, { recursive: true });

const powershell = (script) =>
  execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim();

function screenshot(name) {
  const file = join(process.cwd(), SCREENSHOTS, `${name}.png`);
  powershell(`
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
    $image.Save('${file}')
    $small = New-Object System.Drawing.Bitmap $image, 1024, 768
    $small.Save('${file}.jpg', [System.Drawing.Imaging.ImageFormat]::Jpeg)`);
  console.log(`IMAGE ${name} ${readFileSync(`${file}.jpg`, "base64")}`);
}

async function until(what, seconds, look) {
  for (let left = seconds; left > 0; left--) {
    const found = await look();
    if (found) return console.log(`ok: ${what}`);
    await sleep(1000);
  }
  screenshot("failed");
  console.log(powershell("Get-Process chompy, msedgewebview2, mpv -ErrorAction SilentlyContinue"));
  throw new Error(`Timed out: ${what}`);
}

/** Runs code in the page of the app and returns the result. */
async function connect() {
  let page;
  let last;
  await until("the window opens", 60, async () => {
    const pages = await fetch("http://127.0.0.1:9222/json")
      .then((answer) => answer.json())
      .catch(() => []);
    if (JSON.stringify(pages) !== last) console.log((last = JSON.stringify(pages)));
    page = pages.find((page) => page.type === "page" && page.url.includes("tauri.localhost"));
    return page;
  });
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve) => socket.addEventListener("open", resolve));
  let count = 0;
  return (expression) =>
    new Promise((resolve, reject) => {
      const id = ++count;
      socket.addEventListener("message", function answer({ data }) {
        const message = JSON.parse(data);
        if (message.id !== id) return;
        socket.removeEventListener("message", answer);
        const { result, exceptionDetails } = message.result;
        if (exceptionDetails) {
          reject(new Error(String(result.description ?? result.value)));
        } else resolve(result.value);
      });
      const params = { expression, awaitPromise: true, returnByValue: true };
      socket.send(JSON.stringify({ id, method: "Runtime.evaluate", params }));
    });
}

const invoke = (command, options) =>
  `window.__TAURI_INTERNALS__.invoke("${command}", ${JSON.stringify(options ?? {})})`;

createServer((request, answer) => {
  if (request.url !== "/latest.json") return createReadStream(newSetup).pipe(answer);
  const entry = {
    url: `http://127.0.0.1:8899/${basename(newSetup)}`,
    signature: readFileSync(`${newSetup}.sig`, "utf8"),
  };
  answer.end(JSON.stringify({ version: "99.0.0", platforms: { "windows-x86_64": entry } }));
}).listen(8899, "127.0.0.1");

execFileSync(oldSetup, ["/S"]);
await until("the app is installed", 60, () => existsSync(join(APP, "chompy.exe")));

const clip = join(homedir(), "Videos", "Chompy", "Test clip.mp4");
mkdirSync(join(clip, ".."), { recursive: true });
const mpv = join(APP, "programs", "mpv", "mpv.exe");
const picture = "av://lavfi:testsrc=duration=120:size=1280x720:rate=30";
execFileSync(mpv, [picture, "--no-config", "--ovc=mpeg4", `--o=${clip}`]);

spawn(join(APP, "chompy.exe"), {
  detached: true,
  stdio: "ignore",
}).unref();
const run = await connect();

await run(invoke("prepare_programs"));
const report = await run(invoke("check_tools"));
console.log(JSON.stringify(report, null, 2));
if (!report.ready) throw new Error("Some programs are missing.");
await sleep(3000);
screenshot("start");

// Not a condition, because servers like this one are often refused.
await run(invoke("search_videos", { query: "blender open movie" })).then(
  (videos) => console.log(`Search found ${videos.length} videos`),
  (error) => console.log(`Search failed: ${error.message}`),
);

await run(`(async () => {
  window.seen = [];
  const { invoke, transformCallback } = window.__TAURI_INTERNALS__;
  for (const event of ["player-status", "player-property"]) {
    const handler = transformCallback(({ payload }) => window.seen.push(JSON.stringify(payload)));
    await invoke("plugin:event|listen", { event, target: { kind: "Any" }, handler });
  }
})()`);
const click = (label) =>
  run(`(() => {
    const matches = [...document.querySelectorAll("button, a, [role=button]")]
      .filter((item) => (item.ariaLabel ?? item.title + item.textContent).includes("${label}"));
    matches[0]?.click();
    return matches.length > 0;
  })()`);
await until("the downloads page opens", 10, () => click("Downloads"));
await sleep(3000);
screenshot("downloads");
await until("the clip can be chosen", 20, () => click("Test clip"));
await until("the clip plays", 30, () =>
  run(`window.seen.some((entry) => entry.includes("ready"))`),
);
await sleep(4000);
screenshot("playing");
console.log(await run(`window.seen.slice(-3).join("\\n")`));

// Started while the video plays, because running programs cannot be replaced.
if (!(await run(invoke("check_update")))) throw new Error("The update was not found.");
const version = () => powershell(`(Get-Item '${join(APP, "chompy.exe")}').VersionInfo.FileVersion`);
console.log(`Installed: ${version()}`);
run(invoke("install_update")).catch((error) => console.log(`Update failed: ${error.message}`));
await until("the new version is installed", 120, () => version().startsWith("99.0.0"));
await until("the new version runs", 60, () =>
  powershell("(Get-Process chompy -ErrorAction SilentlyContinue).Count -gt 0").includes("True"),
);
await sleep(8000);
screenshot("updated");
process.exit(0);
