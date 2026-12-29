//! Finds the external programs Chompy uses to play videos.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use serde::Serialize;

use crate::programs;

/// JavaScript runtimes in order of preference: program name, name for yt-dlp.
/// One that comes with the app goes first.
const JS_RUNTIMES: [(&str, &str); 3] = [("deno", "deno"), ("qjs", "quickjs"), ("node", "node")];

pub struct Tools {
    pub mpv: PathBuf,
    pub yt_dlp: PathBuf,
    /// Name and path of the runtime as yt-dlp expects them.
    pub js_runtime: String,
    /// Only needed to download videos in good quality.
    pub ffmpeg: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Tool {
    name: &'static str,
    purpose: &'static str,
    found: bool,
    version: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolReport {
    tools: Vec<Tool>,
    ready: bool,
    install_hint: &'static str,
}

/// Common folders in the home directory, then PATH. Programs launched from the
/// start menu often do not see the home folders. They come first because a
/// self-installed yt-dlp is usually newer than the distribution package.
pub fn search_path() -> OsString {
    let current = env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = env::home_dir() {
        dirs.extend([home.join(".local/bin"), home.join(".deno/bin")]);
    }
    dirs.extend(env::split_paths(&current));
    #[cfg(windows)]
    {
        let base = |name: &str| env::var_os(name).map(PathBuf::from);
        dirs.extend(base("LOCALAPPDATA").map(|dir| dir.join("Microsoft/WinGet/Links")));
        dirs.extend(base("LOCALAPPDATA").map(|dir| dir.join("Programs/mpv")));
        dirs.extend(base("ProgramFiles").map(|dir| dir.join("MPV Player")));
    }
    env::join_paths(dirs).unwrap_or(current)
}

/// Looks for a program of the system, not for one that came with the app.
pub fn find(program: &str) -> Option<PathBuf> {
    let app_dir = env::var_os("APPDIR").map(PathBuf::from);
    which::which_in_global(program, Some(search_path()))
        .ok()?
        .find(|path| app_dir.as_ref().is_none_or(|dir| !path.starts_with(dir)))
}

/// On Linux, the system's own mpv and ffmpeg fit its graphics drivers best.
fn find_media(program: &str) -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        find(program).or_else(|| programs::bundled(program))
    } else {
        programs::bundled(program).or_else(|| find(program))
    }
}

fn find_yt_dlp() -> Option<PathBuf> {
    programs::yt_dlp().or_else(|| find("yt-dlp"))
}

fn find_js_runtime() -> Option<(PathBuf, &'static str)> {
    let search = |find: &dyn Fn(&str) -> Option<PathBuf>| {
        let mut runtimes = JS_RUNTIMES.iter();
        runtimes.find_map(|(program, name)| find(program).map(|path| (path, *name)))
    };
    search(&programs::bundled).or_else(|| search(&find))
}

pub fn locate() -> Option<Tools> {
    let (js_path, js_name) = find_js_runtime()?;
    Some(Tools {
        mpv: find_media("mpv")?,
        yt_dlp: find_yt_dlp()?,
        js_runtime: format!("{js_name}:{}", js_path.display()),
        ffmpeg: find_media("ffmpeg"),
    })
}

impl Tools {
    /// A yt-dlp call that ignores the user's own settings, which could contain
    /// browser cookies.
    pub fn yt_dlp_command(&self) -> Command {
        let mut command = command(&self.yt_dlp);
        command.args([
            "--ignore-config",
            "--no-warnings",
            // Otherwise Windows damages special characters in error messages.
            "--encoding",
            "utf-8",
            "--js-runtimes",
            &self.js_runtime,
        ]);
        command
    }
}

/// Options for mpv when it opens a file that anyone may have made.
///
/// Some formats are lists of other files and addresses, whatever the name says.
/// A prepared "video" could use them to open files of this computer or to
/// contact others, so only formats that contain the video itself are allowed.
pub const ONLY_VIDEOS: [&str; 7] = [
    "--ytdl=no",
    "--demuxer=lavf",
    "--demuxer-lavf-o-append=format_whitelist=mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpeg,mpegts,mpegvideo,mp3,ogg,flac,wav,aac",
    "--demuxer-lavf-o-append=protocol_whitelist=file,http,tcp",
    "--ordered-chapters=no",
    "--access-references=no",
    "--sub-auto=no",
];

/// Builds a command with a clean environment.
///
/// Inside an AppImage, variables like LD_LIBRARY_PATH point to bundled
/// libraries, which would crash the system's mpv and yt-dlp.
pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);

    if let Some(app_dir) = env::var_os("APPDIR").map(PathBuf::from) {
        for (key, value) in env::vars_os() {
            let entries: Vec<PathBuf> = env::split_paths(&value).collect();
            let kept: Vec<&PathBuf> = entries
                .iter()
                .filter(|p| !p.starts_with(&app_dir))
                .collect();
            if kept.len() == entries.len() {
                continue;
            }
            match env::join_paths(&kept) {
                Ok(joined) if !joined.is_empty() => command.env(&key, joined),
                _ => command.env_remove(&key),
            };
        }
    }
    command.env("PATH", search_path());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Shown instead of advice for the command line, such as to hand over cookies.
pub const REFUSED: &str = "The video site takes this connection for a bot and refuses to answer. \
    This often passes after a while. A VPN can be the reason.";

/// Shortens "ERROR: [youtube] abc: Video unavailable" to the readable part.
pub fn readable_error(line: &str) -> Option<String> {
    let (_, message) = line.split_once("ERROR: ")?;
    if message.contains("not a bot") {
        return Some(REFUSED.to_owned());
    }
    let message = match message
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(": "))
    {
        Some((_, text)) => text,
        None => message,
    };
    Some(message.trim().to_owned())
}

fn version(program: &Path) -> Option<String> {
    let output = command(program).arg("--version").output().ok()?;
    first_version(&String::from_utf8_lossy(&output.stdout))
}

/// The first word that looks like a version number.
fn first_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|word| word.trim_start_matches('v'))
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .map(str::to_owned)
}

pub fn report() -> ToolReport {
    let tool = |name, purpose, path: Option<PathBuf>| Tool {
        name,
        purpose,
        found: path.is_some(),
        version: path.as_deref().and_then(version),
    };
    let (js_path, js_name) = match find_js_runtime() {
        Some((path, name)) => (Some(path), name),
        None => (None, "deno"),
    };
    let tools = vec![
        tool("mpv", "plays the video", find_media("mpv")),
        tool("yt-dlp", "finds the video stream", find_yt_dlp()),
        tool(js_name, "needed by yt-dlp", js_path),
    ];
    ToolReport {
        ready: tools.iter().all(|tool| tool.found),
        tools,
        install_hint: install_hint(),
    }
}

#[cfg(windows)]
fn install_hint() -> &'static str {
    "winget install yt-dlp.yt-dlp DenoLand.Deno shinchiro.mpv"
}

#[cfg(not(windows))]
fn install_hint() -> &'static str {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    linux_hint(&release)
}

#[cfg(any(not(windows), test))]
fn linux_hint(os_release: &str) -> &'static str {
    let ids: Vec<&str> = os_release
        .lines()
        .filter_map(|line| {
            line.strip_prefix("ID=")
                .or_else(|| line.strip_prefix("ID_LIKE="))
        })
        .flat_map(|value| value.trim_matches('"').split_whitespace())
        .collect();

    if ids.contains(&"arch") {
        "sudo pacman -S mpv yt-dlp yt-dlp-ejs deno"
    } else if ids.contains(&"fedora") {
        "sudo dnf install mpv nodejs pipx\npipx install \"yt-dlp[default]\""
    } else if ids.contains(&"debian") {
        // The packaged yt-dlp is usually too old here.
        "sudo apt install mpv pipx curl unzip\npipx install \"yt-dlp[default]\"\ncurl -fsSL https://deno.land/install.sh | sh"
    } else {
        "Install mpv, yt-dlp and deno with your package manager"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions() {
        assert_eq!(
            first_version("mpv v0.41.0 Copyright").as_deref(),
            Some("0.41.0")
        );
        assert_eq!(first_version("2026.08.19\n").as_deref(), Some("2026.08.19"));
        assert_eq!(
            first_version("deno 2.6.6 (stable)").as_deref(),
            Some("2.6.6")
        );
        assert_eq!(first_version("nothing"), None);
    }

    #[test]
    fn shortens_errors() {
        let line = "[ytdl_hook] ERROR: [youtube] abc_DEF-123: Video unavailable\n";
        assert_eq!(readable_error(line).as_deref(), Some("Video unavailable"));
        assert_eq!(
            readable_error("ERROR: No network").as_deref(),
            Some("No network")
        );
        assert_eq!(readable_error("all good"), None);
        // Some systems damage the apostrophe.
        let line =
            "ERROR: [youtube] abc: Sign in to confirm you\u{fffd}re not a bot. Use --cookies";
        assert_eq!(readable_error(line).as_deref(), Some(REFUSED));
    }

    #[test]
    fn picks_hint_by_distribution() {
        assert!(linux_hint("NAME=\"Arch Linux\"\nID=arch\n").contains("pacman"));
        assert!(linux_hint("ID=fedora\n").contains("dnf"));
        assert!(linux_hint("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n").contains("apt"));
        assert!(linux_hint("ID=debian\n").contains("apt"));
        assert!(linux_hint("ID=void\n").contains("package manager"));
    }
}
