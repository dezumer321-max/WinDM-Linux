//! Linux browser native-messaging host discovery and registration.
//! Mirrors what the Windows setup does automatically: finds `windm-nmhost`,
//! reads the pinned Chrome extension ID, and installs `com.windm.host.json`
//! for every detected Chromium-family browser (Chrome, Chromium, Edge, Brave).

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};

pub const HOST_NAME: &str = "com.windm.host";
const DEFAULT_EXTENSION_ID: &str = "gnpbidgogelnpdkjggbjmeghpfmmkadf";
const FIREFOX_EXTENSION_ID: &str = "windm@app.windm.desktop";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserHostStatus {
    pub host_found: bool,
    pub host_path: Option<String>,
    pub extension_id: String,
    pub detected_browsers: Vec<String>,
    pub registered_browsers: Vec<String>,
}

struct Target {
    id: &'static str,
    label: &'static str,
    manifest_rel: &'static str,
    bins: &'static [&'static str],
    config_rel: &'static str,
    firefox: bool,
}

const TARGETS: &[Target] = &[
    Target {
        id: "chrome",
        label: "Google Chrome",
        manifest_rel: ".config/google-chrome/NativeMessagingHosts",
        bins: &["google-chrome", "google-chrome-stable"],
        config_rel: ".config/google-chrome",
        firefox: false,
    },
    Target {
        id: "chromium",
        label: "Chromium",
        manifest_rel: ".config/chromium/NativeMessagingHosts",
        bins: &["chromium", "chromium-browser"],
        config_rel: ".config/chromium",
        firefox: false,
    },
    Target {
        id: "edge",
        label: "Microsoft Edge",
        manifest_rel: ".config/microsoft-edge/NativeMessagingHosts",
        bins: &["microsoft-edge", "microsoft-edge-stable"],
        config_rel: ".config/microsoft-edge",
        firefox: false,
    },
    Target {
        id: "brave",
        label: "Brave",
        manifest_rel: ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts",
        bins: &["brave-browser", "brave"],
        config_rel: ".config/BraveSoftware/Brave-Browser",
        firefox: false,
    },
    Target {
        id: "firefox",
        label: "Firefox",
        manifest_rel: ".mozilla/native-messaging-hosts",
        bins: &["firefox", "firefox-esr"],
        config_rel: ".mozilla/firefox",
        firefox: true,
    },
];

fn in_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join(name).is_file()))
}

fn target_detected(home: &Path, t: &Target) -> bool {
    home.join(t.config_rel).is_dir() || t.bins.iter().any(|b| in_path(b))
}

fn manifest_valid(home: &Path, t: &Target, expected_host: Option<&Path>) -> bool {
    let path = home.join(t.manifest_rel).join(format!("{HOST_NAME}.json"));
    let Ok(bytes) = std::fs::read(&path) else { return false };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return false };
    if v["name"].as_str() != Some(HOST_NAME) {
        return false;
    }
    let Some(host_str) = v["path"].as_str() else { return false };
    if !Path::new(host_str).is_file() {
        return false;
    }
    if let Some(exp) = expected_host {
        if Path::new(host_str) != exp {
            return false;
        }
    }
    true
}

pub fn extension_dir_named(app: &AppHandle, resource_name: &str, dev_name: &str) -> Option<PathBuf> {
    if let Ok(res) = app.path().resource_dir() {
        let bundled = res.join(resource_name);
        if bundled.is_dir() {
            return Some(bundled);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(resource_name));
            candidates.push(dir.join(format!("../../{dev_name}")));
            candidates.push(dir.join(format!("../../../{dev_name}")));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(dev_name));
        candidates.push(cwd.join(format!("../{dev_name}")));
    }
    candidates.into_iter().find(|p| p.join("manifest.json").is_file()).and_then(|p| p.canonicalize().ok())
}

/// Finds `browser-extension/` in packaged resources, or falls back to the repo's
/// `extension-chrome/` folder during `tauri dev` / debug builds.
pub fn extension_dir(app: &AppHandle) -> Option<PathBuf> {
    extension_dir_named(app, "browser-extension", "extension-chrome")
}

/// Finds `browser-extension-firefox/` in packaged resources, or falls back to `extension-firefox/`.
pub fn firefox_extension_dir(app: &AppHandle) -> Option<PathBuf> {
    extension_dir_named(app, "browser-extension-firefox", "extension-firefox")
}

/// Finds `windm-nmhost` next to the app binary, in packaged resources, or in
/// `target/{release,debug}/` during development.
pub fn find_host_binary(app: Option<&AppHandle>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(a) = app {
        if let Ok(res) = a.path().resource_dir() {
            candidates.push(res.join("windm-nmhost"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("windm-nmhost"));
            candidates.push(dir.join("../release/windm-nmhost"));
            candidates.push(dir.join("../../target/release/windm-nmhost"));
        }
    }
    for p in ["/usr/lib/WinDM/windm-nmhost", "/usr/bin/windm-nmhost", "/usr/local/bin/windm-nmhost"] {
        candidates.push(PathBuf::from(p));
    }
    candidates.into_iter().find(|p| p.is_file()).map(|p| p.canonicalize().unwrap_or(p))
}

pub fn extension_id(app: Option<&AppHandle>) -> String {
    if let Some(a) = app {
        if let Some(dir) = extension_dir(a) {
            if let Ok(text) = std::fs::read_to_string(dir.join("extension_id.txt")) {
                let id = text.trim();
                if !id.is_empty() {
                    return id.to_string();
                }
            }
        }
    }
    DEFAULT_EXTENSION_ID.to_string()
}

pub fn build_status(app: Option<&AppHandle>) -> BrowserHostStatus {
    let host = find_host_binary(app);
    let ext_id = extension_id(app);
    let Some(home) = dirs::home_dir() else {
        return BrowserHostStatus {
            host_found: host.is_some(),
            host_path: host.map(|p| p.display().to_string()),
            extension_id: ext_id,
            detected_browsers: Vec::new(),
            registered_browsers: Vec::new(),
        };
    };
    let mut detected = Vec::new();
    let mut registered = Vec::new();
    for t in TARGETS {
        if target_detected(&home, t) {
            detected.push(t.label.to_string());
            if manifest_valid(&home, t, host.as_deref()) {
                registered.push(t.label.to_string());
            }
        }
    }
    BrowserHostStatus {
        host_found: host.is_some(),
        host_path: host.map(|p| p.display().to_string()),
        extension_id: ext_id,
        detected_browsers: detected,
        registered_browsers: registered,
    }
}

pub(crate) fn manifest_bytes(host: &Path, ext_id: &str) -> Result<Vec<u8>, String> {
    let manifest = serde_json::json!({
        "name": HOST_NAME,
        "description": "WinDM native messaging host",
        "path": host.display().to_string(),
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{ext_id}/")],
    });
    serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())
}

pub(crate) fn firefox_manifest_bytes(host: &Path, gecko_id: &str) -> Result<Vec<u8>, String> {
    let manifest = serde_json::json!({
        "name": HOST_NAME,
        "description": "WinDM native messaging host",
        "path": host.display().to_string(),
        "type": "stdio",
        "allowed_extensions": [gecko_id],
    });
    serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())
}

/// Registers `com.windm.host.json` for every detected Chromium-family browser and Firefox (no root required).
pub fn register_detected(app: Option<&AppHandle>) -> Result<BrowserHostStatus, String> {
    #[cfg(not(target_os = "linux"))]
    {
        return Ok(build_status(app));
    }
    #[cfg(target_os = "linux")]
    {
        let host = find_host_binary(app)
            .ok_or_else(|| "Browser helper binary (windm-nmhost) wasn't found. Build it with `cargo build --release -p windm-nmhost`.".to_string())?;
        let ext_id = extension_id(app);
        let home = dirs::home_dir().ok_or_else(|| "Could not determine home directory".to_string())?;
        let chrome_bytes = manifest_bytes(&host, &ext_id)?;
        let firefox_bytes = firefox_manifest_bytes(&host, FIREFOX_EXTENSION_ID)?;
        let mut any = false;
        for t in TARGETS {
            if !target_detected(&home, t) {
                continue;
            }
            let dir = home.join(t.manifest_rel);
            std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
            let path = dir.join(format!("{HOST_NAME}.json"));
            let bytes = if t.firefox { &firefox_bytes } else { &chrome_bytes };
            std::fs::write(&path, bytes).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
            tracing::info!("registered native messaging host for {} ({})", t.label, t.id);
            any = true;
        }
        if !any {
            return Err("No supported browser (Chrome, Chromium, Edge, Brave, or Firefox) was detected.".into());
        }
        Ok(build_status(app))
    }
}

#[tauri::command]
pub fn browser_host_status(app: AppHandle) -> BrowserHostStatus {
    build_status(Some(&app))
}

#[tauri::command]
pub fn register_browser_host(app: AppHandle) -> Result<BrowserHostStatus, String> {
    register_detected(Some(&app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_has_expected_chrome_native_messaging_shape() {
        let bytes = manifest_bytes(Path::new("/usr/lib/WinDM/windm-nmhost"), DEFAULT_EXTENSION_ID).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["name"], HOST_NAME);
        assert_eq!(v["type"], "stdio");
        assert_eq!(v["path"], "/usr/lib/WinDM/windm-nmhost");
        assert_eq!(v["allowed_origins"][0], format!("chrome-extension://{DEFAULT_EXTENSION_ID}/"));
    }

    #[test]
    fn firefox_manifest_uses_allowed_extensions() {
        let bytes = firefox_manifest_bytes(Path::new("/usr/lib/WinDM/windm-nmhost"), FIREFOX_EXTENSION_ID).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["name"], HOST_NAME);
        assert_eq!(v["type"], "stdio");
        assert_eq!(v["allowed_extensions"][0], FIREFOX_EXTENSION_ID);
        assert!(v.get("allowed_origins").is_none());
    }
}
