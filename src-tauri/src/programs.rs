//! The programs that come with the app, and yt-dlp, which it fetches itself.
//!
//! Video sites change all the time, so yt-dlp has to be newer than the app. Its
//! official releases are downloaded into the app's own folder, checked, and
//! replaced whenever there is a new one.

use std::{
    env,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, SystemTime},
};

use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::tools;

const RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
const SUMS: &str = "SHA2-256SUMS";
/// The folder variants start faster than the single files.
const PACKAGE: &str = if cfg!(all(windows, target_arch = "aarch64")) {
    "yt-dlp_win_arm64.zip"
} else if cfg!(windows) {
    "yt-dlp_win.zip"
} else if cfg!(target_arch = "aarch64") {
    "yt-dlp_linux_aarch64.zip"
} else {
    "yt-dlp_linux.zip"
};
const MAX_SIZE: u64 = 200 * 1024 * 1024;
/// How often the app looks for a new version, and how often after a failure.
pub const REGULARLY: Duration = Duration::from_secs(12 * 3600);
pub const AFTER_FAILURE: Duration = Duration::from_secs(3600);

static FOLDERS: OnceLock<Folders> = OnceLock::new();
static UPDATING: Mutex<()> = Mutex::new(());

struct Folders {
    /// Comes with the app. Missing when it was built from source.
    bundled: PathBuf,
    fetched: PathBuf,
}

pub fn set_folders(app: &AppHandle) -> tauri::Result<()> {
    let bundled = app.path().resource_dir()?.join("programs");
    let fetched = app.path().app_data_dir()?.join("programs");
    let _ = FOLDERS.set(Folders { bundled, fetched });
    Ok(())
}

fn program(folder: &Path, name: &str) -> Option<PathBuf> {
    let path = folder.join(name).with_extension(env::consts::EXE_EXTENSION);
    path.is_file().then_some(path)
}

pub fn bundled(name: &str) -> Option<PathBuf> {
    let folder = &FOLDERS.get()?.bundled;
    // Inside an AppImage, programs with libraries lie where those are found.
    let app_image = || program(&Path::new(&env::var_os("APPDIR")?).join("usr/bin"), name);
    program(folder, name)
        .or_else(|| program(&folder.join(name), name))
        .or_else(app_image)
}

/// The yt-dlp that the app has fetched.
pub fn yt_dlp() -> Option<PathBuf> {
    let folder = &FOLDERS.get()?.fetched;
    installed(folder).map(|(_, path)| path)
}

/// Checksum and path of the version in use.
fn installed(folder: &Path) -> Option<(String, PathBuf)> {
    let current = fs::read_to_string(folder.join("current")).ok()?;
    let sum = current.trim().to_owned();
    let is_name = !sum.is_empty() && sum.bytes().all(|b| b.is_ascii_hexdigit());
    let path = executable(&folder.join(is_name.then_some(&sum)?))?;
    Some((sum, path))
}

fn executable(folder: &Path) -> Option<PathBuf> {
    let name = PACKAGE.trim_end_matches(".zip");
    program(folder, name).or_else(|| program(folder, "yt-dlp"))
}

/// Fetches yt-dlp if it is missing, or if there is a newer version and the last
/// look was longer ago than `interval`. Returns whether anything changed.
pub fn update(interval: Duration, progress: impl Fn(u64)) -> Result<bool, String> {
    let folder = &FOLDERS.get().ok_or("The app is still starting.")?.fetched;
    let _updating = UPDATING.lock().unwrap();
    let checked = folder.join("checked");
    let age = fs::metadata(&checked)
        .and_then(|file| file.modified())
        .map(|time| SystemTime::now().duration_since(time).unwrap_or_default());
    let known = installed(folder).map(|(sum, _)| sum);
    if known.is_some() && age.is_ok_and(|age| age < interval) {
        return Ok(false);
    }
    let failed = |error: &dyn std::fmt::Display| format!("yt-dlp could not be fetched: {error}");
    fs::create_dir_all(folder).map_err(|error| failed(&error))?;

    let agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(1800)))
        .build()
        .new_agent();
    let get = |file: &str| agent.get(format!("{RELEASES}/{file}")).call();
    let sums = get(SUMS)
        .and_then(|mut answer| answer.body_mut().read_to_string())
        .map_err(|error| failed(&error))?;
    let expected = sum_of(PACKAGE, &sums).ok_or_else(|| failed(&"no checksum"))?;
    let done = || {
        let _ = fs::write(&checked, "");
    };
    if known.as_deref() == Some(expected) {
        done();
        return Ok(false);
    }

    let archive = folder.join("download");
    let mut answer = get(PACKAGE).map_err(|error| failed(&error))?;
    let size = answer.body().content_length().unwrap_or_default();
    let body = answer.body_mut().with_config().limit(MAX_SIZE).reader();
    let actual = save(body, &archive, |bytes| {
        progress((bytes * 100).checked_div(size).unwrap_or_default());
    });
    if actual.map_err(|error| failed(&error))? != expected {
        let _ = fs::remove_file(&archive);
        return Err(failed(&"the download is damaged"));
    }
    install(&archive, folder, expected).map_err(|error| failed(&error))?;
    done();
    Ok(true)
}

/// Finds the line "checksum  file".
fn sum_of<'a>(file: &str, sums: &'a str) -> Option<&'a str> {
    let mut lines = sums
        .lines()
        .filter_map(|line| line.split_once(char::is_whitespace));
    let (sum, _) = lines.find(|(_, name)| name.trim() == file)?;
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then_some(sum)
}

/// Returns the checksum of what was written.
fn save(mut source: impl Read, target: &Path, progress: impl Fn(u64)) -> io::Result<String> {
    let mut file = File::create(target)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    let mut written = 0;
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
        file.write_all(&buffer[..count])?;
        written += count as u64;
        progress(written);
    }
    file.sync_all()?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Each version gets a folder of its own, because the previous one may be running.
fn install(archive: &Path, folder: &Path, sum: &str) -> io::Result<()> {
    let target = folder.join(sum);
    let _ = fs::remove_dir_all(&target);
    let unpacked = zip::ZipArchive::new(File::open(archive)?)
        .and_then(|mut archive| archive.extract(&target))
        .map_err(io::Error::other);
    let _ = fs::remove_file(archive);
    unpacked?;
    let works = executable(&target).is_some_and(|path| {
        make_executable(&path);
        let output = tools::command(&path).arg("--version").output();
        output.is_ok_and(|output| output.status.success())
    });
    if !works {
        let _ = fs::remove_dir_all(&target);
        return Err(io::Error::other("it does not run on this system"));
    }

    fs::write(folder.join("current.new"), sum)?;
    fs::rename(folder.join("current.new"), folder.join("current"))?;
    for entry in fs::read_dir(folder)?.flatten() {
        if entry.path().is_dir() && entry.path() != target {
            // Fails on Windows while the old version runs. The next update tries again.
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_checksums() {
        let sum = "a".repeat(64);
        let sums = format!(
            "{}  yt-dlp\n{sum}  yt-dlp_linux.zip\nshort  other\n",
            "b".repeat(64)
        );
        assert_eq!(sum_of("yt-dlp_linux.zip", &sums), Some(sum.as_str()));
        assert_eq!(sum_of("other", &sums), None);
        assert_eq!(sum_of("missing", &sums), None);
    }

    #[test]
    #[cfg(unix)]
    fn installs_and_replaces() {
        let folder = env::temp_dir().join(format!("chompy-programs-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let archive = folder.join("download");
        let pack = |script: &str| {
            let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
            let name = PACKAGE.trim_end_matches(".zip");
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(script.as_bytes()).unwrap();
            zip.finish().unwrap();
        };
        pack("#!/bin/sh\necho 1\n");
        install(&archive, &folder, "aa").unwrap();
        assert_eq!(installed(&folder).unwrap().0, "aa");
        pack("#!/bin/sh\nexit 1\n");
        assert!(install(&archive, &folder, "bb").is_err());
        assert_eq!(installed(&folder).unwrap().0, "aa");
        pack("#!/bin/sh\necho 2\n");
        install(&archive, &folder, "cc").unwrap();
        assert_eq!(installed(&folder).unwrap().0, "cc");
        assert!(!folder.join("aa").exists() && !folder.join("bb").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    /// Fetches the real yt-dlp and starts it.
    #[test]
    #[ignore = "downloads a large file"]
    fn fetches_yt_dlp() {
        let folder = env::temp_dir().join(format!("chompy-fetch-{}", std::process::id()));
        let _ = FOLDERS.set(Folders {
            bundled: folder.join("none"),
            fetched: folder.clone(),
        });
        assert_eq!(update(REGULARLY, |_| {}), Ok(true));
        assert!(yt_dlp().is_some());
        assert_eq!(update(Duration::ZERO, |_| {}), Ok(false));
        fs::remove_dir_all(folder).unwrap();
    }
}
