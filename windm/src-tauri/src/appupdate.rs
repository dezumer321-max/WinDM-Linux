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
    Downloading { version: String, percent: u8 },
    /// Downloaded and checksum/signature-checked; installs on Restart now or when WinDM quits.
    Ready { version: String },
    /// Restart now was pressed while downloads were running: installs when they finish.
    Waiting { version: String },
    Failed { message: String },
}

#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LinuxPkgKind {
    AppImage,
    Deb,
    Rpm,
}

#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Debug)]
struct LinuxAsset {
    version: String,
    file_name: String,
    url: String,
    sums_url: Option<String>,
    kind: LinuxPkgKind,
}

#[derive(Default)]
pub struct AppUpdate {
    state: Mutex<UpdateState>,
    #[cfg(not(target_os = "linux"))]
    found: Mutex<Option<Update>>,
    #[cfg(target_os = "linux")]
    linux_found: Mutex<Option<LinuxAsset>>,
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
fn detect_linux_pkg_kind() -> LinuxPkgKind {
    if std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty()) {
        return LinuxPkgKind::AppImage;
    }
    let report = crate::setup::build_report();
    match report.family.as_str() {
        "debian" => LinuxPkgKind::Deb,
        "fedora" | "suse" => LinuxPkgKind::Rpm,
        _ => LinuxPkgKind::AppImage,
    }
}

#[cfg(any(target_os = "linux", test))]
fn pick_linux_asset(release_json: &serde_json::Value, version: &str, preferred: LinuxPkgKind) -> Option<LinuxAsset> {
    let assets = release_json["assets"].as_array()?;
    let sums_url = assets
        .iter()
        .find(|a| a["name"].as_str() == Some("SHA256SUMS.txt"))
        .and_then(|a| a["browser_download_url"].as_str())
        .map(str::to_string);
    let ext_for = |k: &LinuxPkgKind| match k {
        LinuxPkgKind::AppImage => ".AppImage",
        LinuxPkgKind::Deb => ".deb",
        LinuxPkgKind::Rpm => ".rpm",
    };
    let order = match preferred {
        LinuxPkgKind::AppImage => [LinuxPkgKind::AppImage, LinuxPkgKind::Deb, LinuxPkgKind::Rpm],
        LinuxPkgKind::Deb => [LinuxPkgKind::Deb, LinuxPkgKind::AppImage, LinuxPkgKind::Rpm],
        LinuxPkgKind::Rpm => [LinuxPkgKind::Rpm, LinuxPkgKind::AppImage, LinuxPkgKind::Deb],
    };
    for kind in order {
        let suffix = ext_for(&kind);
        if let Some(found) = assets.iter().find(|a| {
            a["name"].as_str().is_some_and(|n| n.ends_with(suffix))
                && a["browser_download_url"].as_str().is_some()
        }) {
            return Some(LinuxAsset {
                version: version.to_string(),
                file_name: found["name"].as_str()?.to_string(),
                url: found["browser_download_url"].as_str()?.to_string(),
                sums_url,
                kind,
            });
        }
    }
    None
}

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
                let json = resp
                    .text()
                    .await
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
                let Some(json) = json else {
                    set(&app, if user { UpdateState::Latest } else { UpdateState::Idle });
                    u.busy.store(false, Ordering::SeqCst);
                    return;
                };
                let tag = json["tag_name"].as_str().unwrap_or("");
                let clean = tag.trim_start_matches('v').to_string();
                if !clean.is_empty() && is_newer_version(&clean, env!("CARGO_PKG_VERSION")) {
                    let preferred = detect_linux_pkg_kind();
                    if let Some(asset) = pick_linux_asset(&json, &clean, preferred) {
                        *u.linux_found.lock().unwrap() = Some(asset);
                        let auto = app.state::<Shared>().settings().app_auto_update;
                        u.busy.store(false, Ordering::SeqCst);
                        if auto {
                            download(app).await;
                        } else {
                            set(&app, UpdateState::Available { version: clean });
                        }
                        return;
                    }
                    set(&app, UpdateState::Available { version: clean });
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

/// Downloads the version `check` found and checks its SHA-256 / signature.
pub async fn download(app: AppHandle) {
    #[cfg(target_os = "linux")]
    {
        use sha2::Digest;
        let u = app.state::<AppUpdate>();
        let Some(asset) = u.linux_found.lock().unwrap().clone() else { return };
        if u.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let version = asset.version.clone();
        set(&app, UpdateState::Downloading { version: version.clone(), percent: 0 });
        let client = crate::engine::tools_client();
        let saved: Result<PathBuf, String> = async {
            let dir = update_dir();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let part = dir.join(format!("{}.part", asset.file_name));
            let dest = dir.join(&asset.file_name);

            let mut resp = client
                .get(&asset.url)
                .header(reqwest::header::USER_AGENT, format!("WinDM-Linux/{}", env!("CARGO_PKG_VERSION")))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            let total = resp.content_length().unwrap_or(0);
            let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
            let mut hasher = sha2::Sha256::new();
            let mut got = 0u64;
            let mut last = 0u8;
            while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
                use std::io::Write;
                file.write_all(&chunk).map_err(|e| e.to_string())?;
                hasher.update(&chunk);
                got += chunk.len() as u64;
                if total > 0 {
                    let p = ((got * 100) / total).min(100) as u8;
                    if p >= last + 5 || p == 100 {
                        last = p;
                        set(&app, UpdateState::Downloading { version: version.clone(), percent: p });
                    }
                }
            }
            drop(file);
            let actual = format!("{:x}", hasher.finalize());

            // Verify SHA-256 against release SHA256SUMS.txt when published.
            if let Some(sums_url) = &asset.sums_url {
                let list = client
                    .get(sums_url)
                    .header(reqwest::header::USER_AGENT, format!("WinDM-Linux/{}", env!("CARGO_PKG_VERSION")))
                    .send()
                    .await
                    .map_err(|e| {
                        let _ = std::fs::remove_file(&part);
                        format!("Couldn't read checksums: {e}")
                    })?;
                if !list.status().is_success() {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!("Couldn't read checksums (HTTP {}).", list.status()));
                }
                let text = list.text().await.map_err(|e| {
                    let _ = std::fs::remove_file(&part);
                    e.to_string()
                })?;
                let Some(expected) = crate::tools::sha256_from_list(&text, &asset.file_name) else {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!("No checksum found for {} — download discarded.", asset.file_name));
                };
                if actual != expected {
                    let _ = std::fs::remove_file(&part);
                    return Err("Checksum mismatch — download discarded. Try again.".into());
                }
            }
            std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
            Ok(dest)
        }
        .await;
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
    #[cfg(target_os = "linux")]
    {
        let asset_kind = u.linux_found.lock().unwrap().as_ref().map(|a| a.kind.clone());
        let spawned = match asset_kind {
            Some(LinuxPkgKind::AppImage) => {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = std::fs::metadata(&path) {
                    let mut perms = meta.permissions();
                    perms.set_mode(perms.mode() | 0o755);
                    let _ = std::fs::set_permissions(&path, perms);
                }
                if let Some(target) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
                    let script = if quitting {
                        "sleep 1; cp -f \"$1\" \"$2.new\" && chmod 755 \"$2.new\" && mv -f \"$2.new\" \"$2\""
                    } else {
                        "sleep 1; cp -f \"$1\" \"$2.new\" && chmod 755 \"$2.new\" && mv -f \"$2.new\" \"$2\" && exec \"$2\""
                    };
                    std::process::Command::new("sh")
                        .args(["-c", script, "windm-update"])
                        .arg(&path)
                        .arg(&target)
                        .spawn()
                } else {
                    std::process::Command::new("sh")
                        .args(["-c", if quitting { "chmod 755 \"$1\"" } else { "sleep 1; exec \"$1\"" }, "windm-update"])
                        .arg(&path)
                        .spawn()
                }
            }
            Some(LinuxPkgKind::Deb) => {
                let script = if quitting {
                    "pkexec apt-get install -y \"$1\""
                } else {
                    "pkexec apt-get install -y \"$1\" && sleep 1 && nohup \"$(command -v windm || echo /usr/bin/windm)\" </dev/null >/dev/null 2>&1 &"
                };
                std::process::Command::new("sh")
                    .args(["-c", script, "windm-update"])
                    .arg(&path)
                    .spawn()
            }
            Some(LinuxPkgKind::Rpm) => {
                let script = if quitting {
                    "if command -v dnf >/dev/null 2>&1; then pkexec dnf install -y \"$1\"; else pkexec zypper --non-interactive install --allow-unsigned-rpm \"$1\"; fi"
                } else {
                    "if command -v dnf >/dev/null 2>&1; then pkexec dnf install -y \"$1\"; else pkexec zypper --non-interactive install --allow-unsigned-rpm \"$1\"; fi && sleep 1 && nohup \"$(command -v windm || echo /usr/bin/windm)\" </dev/null >/dev/null 2>&1 &"
                };
                std::process::Command::new("sh")
                    .args(["-c", script, "windm-update"])
                    .arg(&path)
                    .spawn()
            }
            None => std::process::Command::new("xdg-open").arg(&path).spawn(),
        };
        if let Err(e) = spawned {
            u.launched.store(false, Ordering::SeqCst);
            crate::errors::report(app, "Updates", "WinDM", &format!("Couldn't start the WinDM update: {e}"), false);
            return;
        }
        if !quitting {
            app.state::<Shared>().pause_all();
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(600)).await;
                app.exit(0);
            });
        }
        return;
    }
    #[cfg(not(target_os = "linux"))]
    {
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

    #[test]
    fn picks_matching_linux_release_asset() {
        let json = serde_json::json!({
            "assets": [
                { "name": "SHA256SUMS.txt", "browser_download_url": "https://example.com/SHA256SUMS.txt" },
                { "name": "WinDM_1.9.42_amd64.deb", "browser_download_url": "https://example.com/WinDM.deb" },
                { "name": "WinDM-1.9.42-1.x86_64.rpm", "browser_download_url": "https://example.com/WinDM.rpm" },
                { "name": "WinDM_1.9.42_amd64.AppImage", "browser_download_url": "https://example.com/WinDM.AppImage" }
            ]
        });
        let deb = super::pick_linux_asset(&json, "1.9.42", super::LinuxPkgKind::Deb).unwrap();
        assert_eq!(deb.file_name, "WinDM_1.9.42_amd64.deb");
        assert_eq!(deb.sums_url.as_deref(), Some("https://example.com/SHA256SUMS.txt"));
        let appimg = super::pick_linux_asset(&json, "1.9.42", super::LinuxPkgKind::AppImage).unwrap();
        assert_eq!(appimg.file_name, "WinDM_1.9.42_amd64.AppImage");
        let rpm = super::pick_linux_asset(&json, "1.9.42", super::LinuxPkgKind::Rpm).unwrap();
        assert_eq!(rpm.file_name, "WinDM-1.9.42-1.x86_64.rpm");
    }
}
