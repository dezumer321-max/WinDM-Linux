//! Automatic app updates (owner, 2026-11-30; plan `docs/plans/app-updates.md`).
//!
//! Once a day (and when "Check for updates" is pressed) WinDM asks the public release page for `latest.json`
//! (Tauri's updater plugin, https://v2.tauri.app/plugin/updater/). A newer version's file is `WinDM-Setup.exe`, signed
//! with WinDM's update key: the plugin's `download` returns it only after checking that signature.
//! - "Update automatically" on (default): it downloads in the background; "Update ready · Restart now" appears.
//!   Restart now installs at once, or as soon as no download is running ("never during a download").
//!   Otherwise ("Later") it installs when WinDM quits.
//! - Off: WinDM only says a new version is out; Download (Settings › General) fetches it, then the same as above.
//!
//! Installing runs WinDM's own setup window (owner: "like our current installation view") with `--update`, and with
//! `--no-start` when WinDM is quitting anyway.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
#[cfg(not(target_os = "linux"))]
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::engine::Shared;

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    /// Checked: this is the newest version.
    Latest,
    /// A newer version is out (Update automatically is off, or its download failed).
    Available { version: String },
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Downloading { version: String, percent: u8 },
    /// Downloaded and signature-checked; installs on Restart now or when WinDM quits.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Ready { version: String },
    /// Restart now was pressed while downloads were running: installs when they finish.
    Waiting { version: String },
    Failed { message: String },
}

#[derive(Default)]
pub struct AppUpdate {
    state: Mutex<UpdateState>,
    #[cfg(not(target_os = "linux"))]
    found: Mutex<Option<Update>>,
    ready: Mutex<Option<PathBuf>>,
    launched: AtomicBool,
    busy: AtomicBool,
}

fn set(app: &AppHandle, s: UpdateState) {
    let u = app.state::<AppUpdate>();
    *u.state.lock().unwrap() = s.clone();
    let _ = app.emit("app-update", s);
}

pub fn state(app: &AppHandle) -> UpdateState {
    app.state::<AppUpdate>().state.lock().unwrap().clone()
}

/// Where the downloaded setup waits (WinDM's own folder in LocalAppData). Emptied at every start: an update that was
/// ready has installed when WinDM quit, and a half-finished one is fetched again.
fn update_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("WinDM").join("update")
}

/// Compares dotted numeric version strings (`"1.9.42"` > `"1.9.41"`).
#[cfg(any(target_os = "linux", test))]
fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    };
    let a = parse(latest);
    let b = parse(current);
    let n = a.len().max(b.len());
    for i in 0..n {
        let ai = *a.get(i).unwrap_or(&0);
        let bi = *b.get(i).unwrap_or(&0);
        if ai != bi {
            return ai > bi;
        }
    }
    false
}

#[cfg(target_os = "linux")]
const LINUX_RELEASES_API: &str = "https://api.github.com/repos/dezumer321-max/WinDM-Linux/releases/latest";
#[cfg(target_os = "linux")]
const LINUX_RELEASES_PAGE: &str = "https://github.com/dezumer321-max/WinDM-Linux/releases/latest";

/// Checks for a newer version. `user` = the Check for updates button (shows "You have the latest version").
pub async fn check(app: AppHandle, user: bool) {
    let u = app.state::<AppUpdate>();
    if u.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    // Already downloaded: nothing to check until it's installed.
    if matches!(state(&app), UpdateState::Ready { .. } | UpdateState::Waiting { .. }) {
        u.busy.store(false, Ordering::SeqCst);
        return;
    }
    set(&app, UpdateState::Checking);
    #[cfg(target_os = "linux")]
    {
        let client = reqwest::Client::builder()
            .user_agent(format!("WinDM-Linux/{}", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .build();
        let res = match client {
            Ok(c) => c.get(LINUX_RELEASES_API).send().await,
            Err(e) => {
                set(&app, if user { UpdateState::Failed { message: format!("Couldn't check for updates: {e}") } } else { UpdateState::Idle });
                u.busy.store(false, Ordering::SeqCst);
                return;
            }
        };
        match res {
            Ok(resp) if resp.status() == reqwest::StatusCode::NOT_FOUND => {
                // No GitHub release published yet — don't spam the error log on startup.
                set(&app, if user { UpdateState::Latest } else { UpdateState::Idle });
            }
            Ok(resp) if resp.status().is_success() => {
                let tag = resp
                    .text()
                    .await
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .and_then(|v| v["tag_name"].as_str().map(str::to_string));
                if let Some(tag) = tag {
                    let clean = tag.trim_start_matches('v').to_string();
                    if is_newer_version(&clean, env!("CARGO_PKG_VERSION")) {
                        set(&app, UpdateState::Available { version: clean });
                    } else {
                        set(&app, if user { UpdateState::Latest } else { UpdateState::Idle });
                    }
                } else {
                    set(&app, if user { UpdateState::Latest } else { UpdateState::Idle });
                }
            }
            Ok(resp) => {
                if user {
                    set(&app, UpdateState::Failed { message: format!("Couldn't check releases (HTTP {}).", resp.status()) });
                } else {
                    set(&app, UpdateState::Idle);
                }
            }
            Err(e) => {
                tracing::debug!("Linux release check failed: {e}");
                set(&app, if user { UpdateState::Failed { message: "Couldn't reach GitHub Releases. Try again later.".into() } } else { UpdateState::Idle });
            }
        }
        u.busy.store(false, Ordering::SeqCst);
    }
    #[cfg(not(target_os = "linux"))]
    {
    let found = match app.updater_builder().timeout(Duration::from_secs(30)).build() {
        Ok(up) => up.check().await,
        Err(e) => Err(e),
    };
    match found {
        Ok(Some(update)) => {
            let version = update.version.clone();
            *u.found.lock().unwrap() = Some(update);
            let auto = app.state::<Shared>().settings().app_auto_update;
            u.busy.store(false, Ordering::SeqCst);
            if auto {
                download(app).await;
            } else {
                set(&app, UpdateState::Available { version });
            }
            return;
        }
        Ok(None) => set(&app, if user { UpdateState::Latest } else { UpdateState::Idle }),
        Err(e) => {
            crate::errors::report(&app, "Updates", "WinDM", &format!("Couldn't check for a new WinDM version: {e}"), false);
            set(&app, if user { UpdateState::Failed { message: "Couldn't reach the update page. Try again later.".into() } } else { UpdateState::Idle });
        }
    }
    u.busy.store(false, Ordering::SeqCst);
    }
}

/// Downloads the version `check` found and checks its signature (Windows),
/// or opens the GitHub Releases page (Linux).
pub async fn download(app: AppHandle) {
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(LINUX_RELEASES_PAGE).spawn();
        let _ = app;
        return;
    }
    #[cfg(not(target_os = "linux"))]
    {
    let u = app.state::<AppUpdate>();
    let Some(update) = u.found.lock().unwrap().clone() else { return };
    if u.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let version = update.version.clone();
    set(&app, UpdateState::Downloading { version: version.clone(), percent: 0 });
    let mut got = 0u64;
    let mut last = 0u8;
    let progress_app = app.clone();
    let v = version.clone();
    let result = update
        .download(
            move |chunk, total| {
                got += chunk as u64;
                let p = total.filter(|t| *t > 0).map(|t| (got * 100 / t).min(100) as u8).unwrap_or(0);
                if p >= last + 5 {
                    last = p;
                    set(&progress_app, UpdateState::Downloading { version: v.clone(), percent: p });
                }
            },
            || {},
        )
        .await;
    let saved = result.map_err(|e| e.to_string()).and_then(|bytes| {
        let dir = update_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file_name = if cfg!(windows) { format!("WinDM-Setup-{version}.exe") } else { format!("WinDM-{version}-update") };
        let path = dir.join(file_name);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(path)
    });
    u.busy.store(false, Ordering::SeqCst);
    match saved {
        Ok(path) => {
            *u.ready.lock().unwrap() = Some(path);
            crate::errors::note(&app, "Updates", "WinDM", &format!("WinDM {version} downloaded; it installs on Restart now or when WinDM quits"));
            set(&app, UpdateState::Ready { version });
        }
        Err(e) => {
            crate::errors::report(&app, "Updates", "WinDM", &format!("Couldn't download WinDM {version}: {e}"), false);
            set(&app, UpdateState::Available { version });
        }
    }
    }
}

/// Restart now: installs at once, or once no download is running.
pub fn install_now(app: AppHandle) {
    let (UpdateState::Ready { version } | UpdateState::Waiting { version }) = state(&app) else { return };
    if !app.state::<Shared>().downloads_running() {
        launch(&app, false);
        return;
    }
    set(&app, UpdateState::Waiting { version });
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if !matches!(state(&app), UpdateState::Waiting { .. }) {
                return;
            }
            if !app.state::<Shared>().downloads_running() {
                launch(&app, false);
                return;
            }
        }
    });
}

/// Runs the downloaded setup and quits WinDM. `quitting` = WinDM is closing anyway (don't start it again).
fn launch(app: &AppHandle, quitting: bool) {
    let u = app.state::<AppUpdate>();
    let Some(path) = u.ready.lock().unwrap().clone() else { return };
    if u.launched.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&path) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o755);
            let _ = std::fs::set_permissions(&path, perms);
        }
    }
    let mut args = vec!["--update"];
    if quitting {
        args.push("--no-start");
    }
    let mut cmd = std::process::Command::new(&path);
    cmd.args(&args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(DETACHED_PROCESS);
    }
    if let Err(e) = cmd.spawn() {
        u.launched.store(false, Ordering::SeqCst);
        crate::errors::report(app, "Updates", "WinDM", &format!("Couldn't start the WinDM update: {e}"), false);
        return;
    }
    if !quitting {
        // Same as Quit in the tray: running downloads are saved first (none should be running here).
        app.state::<Shared>().pause_all();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(600)).await;
            app.exit(0);
        });
    }
}

/// WinDM is quitting: a downloaded update installs now (owner: "Later" = install when I quit).
pub fn on_exit(app: &AppHandle) {
    launch(app, true);
}

/// At start: empty the update folder, then check a minute after start and once a day while WinDM runs.
pub fn start(app: AppHandle) {
    let _ = std::fs::remove_dir_all(update_dir());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        loop {
            check(app.clone(), false).await;
            tokio::time::sleep(Duration::from_secs(24 * 60 * 60)).await;
        }
    });
}

#[tauri::command]
pub fn app_update_state(app: AppHandle) -> UpdateState {
    state(&app)
}

#[tauri::command]
pub async fn app_update_check(app: AppHandle) {
    check(app, true).await;
}

#[tauri::command]
pub async fn app_update_download(app: AppHandle) {
    download(app).await;
}

#[tauri::command]
pub fn app_update_install(app: AppHandle) {
    install_now(app);
}

#[cfg(test)]
mod tests {
    use super::is_newer_version;

    #[test]
    fn compares_release_versions() {
        assert!(is_newer_version("1.9.42", "1.9.41"));
        assert!(is_newer_version("v2.0.0", "1.9.41"));
        assert!(!is_newer_version("1.9.41", "1.9.41"));
        assert!(!is_newer_version("v1.9.40", "1.9.41"));
    }
}
