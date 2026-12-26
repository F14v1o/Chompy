//! Findet die externen Programme, mit denen HaiRohr Videos abspielt.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use serde::Serialize;

/// JavaScript-Laufzeiten in der Reihenfolge, in der sie bevorzugt werden:
/// Programmname, Name für yt-dlp.
const JS_RUNTIMES: [(&str, &str); 3] = [("deno", "deno"), ("qjs", "quickjs"), ("node", "node")];

pub struct Tools {
    pub mpv: PathBuf,
    pub yt_dlp: PathBuf,
    /// Name der Laufzeit, wie yt-dlp ihn erwartet.
    pub js_runtime: &'static str,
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

/// Übliche Ordner im Home-Verzeichnis, dann PATH. Aus dem Startmenü gestartete
/// Programme sehen die Home-Ordner oft nicht. Sie stehen vorne, weil ein selbst
/// installiertes yt-dlp meist neuer ist als das aus den Paketquellen.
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
        dirs.extend(base("ProgramFiles").map(|dir| dir.join("mpv")));
    }
    env::join_paths(dirs).unwrap_or(current)
}

fn find(program: &str) -> Option<PathBuf> {
    which::which_in_global(program, Some(search_path()))
        .ok()?
        .next()
}

fn find_js_runtime() -> Option<(PathBuf, &'static str)> {
    JS_RUNTIMES
        .iter()
        .find_map(|(program, name)| find(program).map(|path| (path, *name)))
}

pub fn locate() -> Option<Tools> {
    Some(Tools {
        mpv: find("mpv")?,
        yt_dlp: find("yt-dlp")?,
        js_runtime: find_js_runtime()?.1,
    })
}

/// Startet ein Programm mit sauberer Umgebung.
///
/// In einem AppImage zeigen Variablen wie LD_LIBRARY_PATH auf mitgelieferte
/// Bibliotheken. Damit würden mpv und yt-dlp des Systems abstürzen.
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

fn version(program: &Path) -> Option<String> {
    let output = command(program).arg("--version").output().ok()?;
    first_version(&String::from_utf8_lossy(&output.stdout))
}

/// Das erste Wort, das wie eine Versionsnummer aussieht.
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
        tool("mpv", "spielt das Video ab", find("mpv")),
        tool("yt-dlp", "findet den Videostream", find("yt-dlp")),
        tool(js_name, "wird von yt-dlp gebraucht", js_path),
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
        // yt-dlp aus den Paketquellen ist hier meist zu alt.
        "sudo apt install mpv pipx curl unzip\npipx install \"yt-dlp[default]\"\ncurl -fsSL https://deno.land/install.sh | sh"
    } else {
        "mpv, yt-dlp und deno über die Paketverwaltung installieren"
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
        assert_eq!(first_version("nichts"), None);
    }

    #[test]
    fn picks_hint_by_distribution() {
        assert!(linux_hint("NAME=\"Arch Linux\"\nID=arch\n").contains("pacman"));
        assert!(linux_hint("ID=fedora\n").contains("dnf"));
        assert!(linux_hint("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n").contains("apt"));
        assert!(linux_hint("ID=debian\n").contains("apt"));
        assert!(linux_hint("ID=void\n").contains("Paketverwaltung"));
    }
}
