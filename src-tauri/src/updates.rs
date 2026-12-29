//! Looks for new versions of the app and installs them.
//!
//! Only finished packages can update themselves. They contain the public half of
//! a key and accept nothing that was not signed with the secret half.

use serde::Serialize;
use tauri::{
    utils::{config::BundleType, platform::bundle_type},
    AppHandle, Emitter, Manager,
};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{company::Company, downloads::Downloads, player::Player};

#[derive(Serialize)]
pub struct NewVersion {
    version: String,
    notes: Option<String>,
}

/// Whether this copy of the app can update itself. The key is only added to the
/// configuration while the packages for a release are built.
pub fn is_supported(app: &AppHandle) -> bool {
    let updater = app.config().plugins.0.get("updater");
    let key = updater.and_then(|updater| updater["pubkey"].as_str());
    key.is_some_and(|key| !key.is_empty()) && bundle_type().is_some()
}

async fn look(app: &AppHandle) -> Result<Option<Update>, String> {
    if !is_supported(app) {
        return Ok(None);
    }
    let handle = app.clone();
    let mut updater = app
        .updater_builder()
        // The installer cannot replace programs that are still running.
        .on_before_exit(move || quit_everything(&handle));
    if is_from_pacman() {
        updater = updater.target("linux-x86_64-pacman");
    }
    let updater = updater.build().map_err(|error| error.to_string())?;
    updater
        .check()
        .await
        .map_err(|error| format!("New versions could not be looked up: {error}"))
}

/// The updater knows all packages except the one for Arch.
fn is_from_pacman() -> bool {
    matches!(bundle_type(), Some(BundleType::Pacman))
}

pub async fn check(app: &AppHandle) -> Result<Option<NewVersion>, String> {
    let update = look(app).await?;
    Ok(update.map(|update| NewVersion {
        version: update.version,
        notes: update.body,
    }))
}

/// Downloads the new version, checks its signature, installs it and starts it.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let update = look(app).await?.ok_or("There is no new version.")?;
    let (mut done, mut shown) = (0, 0);
    let package = update
        .download(
            |bytes, total| {
                done += bytes as u64;
                let percent = (done * 100).checked_div(total.unwrap_or(0)).unwrap_or(0);
                if percent != shown {
                    shown = percent;
                    let _ = app.emit("update-progress", percent);
                }
            },
            || {},
        )
        .await
        .map_err(|error| format!("The new version could not be downloaded: {error}"))?;
    // On Linux, this may ask for the password, because it changes the system.
    let installed = tauri::async_runtime::spawn_blocking(move || {
        if is_from_pacman() {
            return install_with_pacman(&package);
        }
        update.install(package).map_err(|error| error.to_string())
    });
    installed
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("The new version could not be installed: {error}"))?;
    quit_everything(app);
    app.restart()
}

/// The package was already checked against its signature.
#[cfg(target_os = "linux")]
fn install_with_pacman(package: &[u8]) -> Result<(), String> {
    use std::{io::Write, path::Path};

    // Only this user can write to it, and its name cannot be guessed.
    let mut file = tempfile::Builder::new()
        .prefix("chompy-")
        .suffix(".pkg.tar.zst")
        .tempfile()
        .map_err(|error| error.to_string())?;
    file.write_all(package).map_err(|error| error.to_string())?;
    let output = crate::tools::command(Path::new("/usr/bin/pkexec"))
        .args(["/usr/bin/pacman", "-U", "--noconfirm"])
        .arg(file.path())
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let errors = String::from_utf8_lossy(&output.stderr);
    let reason = errors.lines().rev().find(|line| !line.trim().is_empty());
    Err(reason.unwrap_or("pacman did not finish").to_owned())
}

#[cfg(not(target_os = "linux"))]
fn install_with_pacman(_: &[u8]) -> Result<(), String> {
    Err("This package is only for Arch.".into())
}

fn quit_everything(app: &AppHandle) {
    app.state::<Player>().stop();
    app.state::<Downloads>().cancel_all();
    app.state::<Company>().leave(app);
}
