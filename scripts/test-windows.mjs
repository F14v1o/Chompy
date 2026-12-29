// Installs the packed app on Windows, plays a video in it and lets it update
// itself. Run on a throwaway machine: test-windows.mjs OLD_SETUP NEW_SETUP
import { execFileSync, spawn } from "node:child_process";
import { createReadStream, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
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
    $image.Save('${file}')`);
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

/** A sound file, in the simplest format there is. */
function silence(seconds) {
  const rate = 8000;
  const header = Buffer.alloc(44);
  header.write("RIFF", 0);
  header.writeUInt32LE(36 + seconds * rate, 4);
  header.write("WAVEfmt ", 8);
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20);
  header.writeUInt16LE(1, 22);
  header.writeUInt32LE(rate, 24);
  header.writeUInt32LE(rate, 28);
  header.writeUInt16LE(1, 32);
  header.writeUInt16LE(8, 34);
  header.write("data", 36);
  header.writeUInt32LE(seconds * rate, 40);
  return Buffer.concat([header, Buffer.alloc(seconds * rate, 128)]);
}

/** Runs code in the page of the app and returns the result. */
async function connect(path = "") {
  let page;
  let last;
  await until(`the window ${path} opens`, 60, async () => {
    const pages = await fetch("http://127.0.0.1:9222/json")
      .then((answer) => answer.json())
      .catch(() => []);
    if (JSON.stringify(pages) !== last) console.log((last = JSON.stringify(pages)));
    page = pages.find((page) => page.type === "page" && new RegExp(`tauri.localhost/${path}$`).test(page.url));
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
mkdirSync(join(clip, "..", "Music"), { recursive: true });
const song = join(clip, "..", "Music", "Test song.wav");
writeFileSync(song, silence(300));
const picture = "av://lavfi:testsrc=duration=120:size=1280x720:rate=30";
execFileSync(mpv, [picture, "--no-config", "--ovc=mpeg4", `--o=${clip}`]);

spawn(join(APP, "chompy.exe"), {
  detached: true,
  stdio: "ignore",
}).unref();
const run = await connect();
await until("the page is ready", 30, () =>
  run("Boolean(window.__TAURI_INTERNALS__?.invoke && document.querySelector('main'))"),
);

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

// ChompyMusic and its floating player
await run(`localStorage.setItem("mode", "music"); localStorage.setItem("overlay", "on")`);
await run("setTimeout(() => location.reload(), 100)");
await sleep(5000);
await until("the songs open", 10, () => click("Downloads"));
await until("the song can be chosen", 20, () => click("Test song"));
const position = () => run(`document.querySelector(".music-bar input")?.valueAsNumber ?? 0`);
await until("the song plays", 30, async () => (await position()) > 1);
screenshot("song");
await run(invoke("plugin:window|minimize", { label: "main" }));
const player = await connect("overlay.html");
await until("the floating player is drawn", 20, () =>
  player(`Boolean(document.querySelector(".overlay .title")?.textContent)`),
);
await sleep(1000);
const mouse = (x, y, press) =>
  powershell(`
    Add-Type -Name Native -Namespace Test -MemberDefinition @'
      [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
      [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, int e);
'@
    [Test.Native]::SetCursorPos(${x}, ${y})
    [Test.Native]::mouse_event(1, 1, 0, 0, 0)
    if (${press ? "$true" : "$false"}) {
      [Test.Native]::mouse_event(2, 0, 0, 0, 0)
      [Test.Native]::mouse_event(4, 0, 0, 0, 0)
    }`);
/** A point in the middle of something in the floating player, on the screen. */
const spot = async (selector) => {
  const [x, y] = await player(`(() => {
    const box = document.querySelector('${selector}').getBoundingClientRect();
    const scale = devicePixelRatio;
    return [(screenX + box.x + box.width / 2) * scale, (screenY + box.y + box.height / 2) * scale];
  })()`);
  return [Math.round(x), Math.round(y)];
};
screenshot("player");
mouse(...(await spot(".overlay")));
await until("it grows under the pointer", 10, () =>
  player(`document.querySelector(".overlay").dataset.expanded === "true"`),
);
await sleep(500);
screenshot("player-expanded");
mouse(...(await spot(".overlay input")), true);
await until("a click moves within the song", 10, async () => (await position()) > 100);
screenshot("player-seek");
mouse(...(await spot('[aria-label="Open Chompy"]')), true);
await until("Chompy comes back", 10, async () =>
  !(await run(invoke("plugin:window|is_minimized", { label: "main" }))),
);
await until("the floating player is gone", 10, async () => {
  const pages = await fetch("http://127.0.0.1:9222/json").then((answer) => answer.json());
  return !pages.some((page) => page.url.includes("overlay.html"));
});
screenshot("opened");

// Started while something plays, because running programs cannot be replaced.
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
