//! Registers windm-nmhost as a Native Messaging host so Chromium-family
//! browsers (Chrome, Chromium, Edge, Brave) and Firefox will launch it for our
//! extension. Firefox uses the same wire protocol with an `allowed_extensions`
//! manifest shape instead of `allowed_origins`.

use serde::Serialize;
use std::io;
use std::path::{Path, PathBuf};

pub const HOST_NAME: &str = "com.windm.host";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Chromium,
    Edge,
    Brave,
    Firefox,
}

impl Browser {
    pub fn parse(s: &str) -> Option<Browser> {
        match s.to_ascii_lowercase().as_str() {
            "chrome" => Some(Browser::Chrome),
            "chromium" => Some(Browser::Chromium),
            "edge" => Some(Browser::Edge),
            "brave" => Some(Browser::Brave),
            "firefox" => Some(Browser::Firefox),
            _ => None,
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn windows_registry_path(self) -> &'static str {
        match self {
            Browser::Chrome => r"Software\Google\Chrome\NativeMessagingHosts",
            Browser::Chromium => r"Software\Chromium\NativeMessagingHosts",
            Browser::Edge => r"Software\Microsoft\Edge\NativeMessagingHosts",
            Browser::Brave => r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
            Browser::Firefox => r"Software\Mozilla\NativeMessagingHosts",
        }
    }
}

#[derive(Serialize)]
struct ChromeManifest {
    name: String,
    description: String,
    path: String,
    #[serde(rename = "type")]
    kind: String,
    allowed_origins: Vec<String>,
}

#[derive(Serialize)]
struct FirefoxManifest {
    name: String,
    description: String,
    path: String,
    #[serde(rename = "type")]
    kind: String,
    allowed_extensions: Vec<String>,
}

fn manifest_json(browser: Browser, name: &str, host_binary: &Path, extension_id: &str) -> io::Result<Vec<u8>> {
    match browser {
        Browser::Firefox => {
            let manifest = FirefoxManifest {
                name: name.to_string(),
                description: "WinDM native messaging host".to_string(),
                path: host_binary.display().to_string(),
                kind: "stdio".to_string(),
                allowed_extensions: vec![extension_id.to_string()],
            };
            serde_json::to_vec_pretty(&manifest).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
        }
        Browser::Chrome | Browser::Chromium | Browser::Edge | Browser::Brave => {
            let manifest = ChromeManifest {
                name: name.to_string(),
                description: "WinDM native messaging host".to_string(),
                path: host_binary.display().to_string(),
                kind: "stdio".to_string(),
                allowed_origins: vec![format!("chrome-extension://{extension_id}/")],
            };
            serde_json::to_vec_pretty(&manifest).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
        }
    }
}

/// Where Linux/macOS expect this browser's native messaging host manifests,
/// for the current user (no root/admin required).
#[cfg(unix)]
fn user_manifest_dir(browser: Browser) -> io::Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| io::Error::other("could not determine home directory"))?;
    let dir = if cfg!(target_os = "macos") {
        match browser {
            Browser::Chrome => home.join("Library/Application Support/Google/Chrome/NativeMessagingHosts"),
            Browser::Chromium => home.join("Library/Application Support/Chromium/NativeMessagingHosts"),
            Browser::Edge => home.join("Library/Application Support/Microsoft Edge/NativeMessagingHosts"),
            Browser::Brave => home.join("Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts"),
            Browser::Firefox => home.join("Library/Application Support/Mozilla/NativeMessagingHosts"),
        }
    } else {
        // Linux: Chromium-family browsers read ~/.config/<name>/NativeMessagingHosts;
        // Firefox reads ~/.mozilla/native-messaging-hosts.
        match browser {
            Browser::Chrome => home.join(".config/google-chrome/NativeMessagingHosts"),
            Browser::Chromium => home.join(".config/chromium/NativeMessagingHosts"),
            Browser::Edge => home.join(".config/microsoft-edge/NativeMessagingHosts"),
            Browser::Brave => home.join(".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"),
            Browser::Firefox => home.join(".mozilla/native-messaging-hosts"),
        }
    };
    Ok(dir)
}

#[cfg(unix)]
pub fn install(browser: Browser, extension_id: &str, host_binary: &Path) -> io::Result<PathBuf> {
    let dir = user_manifest_dir(browser)?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{HOST_NAME}.json"));
    std::fs::write(&path, manifest_json(browser, HOST_NAME, host_binary, extension_id)?)?;
    Ok(path)
}

#[cfg(windows)]
pub fn install(browser: Browser, extension_id: &str, host_binary: &Path) -> io::Result<PathBuf> {
    // The manifest file itself can live anywhere; only its path needs to be
    // registered. We put it beside the host binary.
    let manifest_dir = host_binary
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    std::fs::create_dir_all(&manifest_dir)?;
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    // Chrome/Edge look for the KEY ...\NativeMessagingHosts\com.windm.host whose
    // default value is the manifest path (developer.chrome.com, native messaging,
    // "Native messaging host location" on Windows) — not a value named after the host.
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let manifest_path = manifest_dir.join(format!("{HOST_NAME}.json"));
    std::fs::write(&manifest_path, manifest_json(browser, HOST_NAME, host_binary, extension_id)?)?;
    let (key, _disp) = hkcu.create_subkey(format!("{}\\{HOST_NAME}", browser.windows_registry_path()))?;
    key.set_value("", &manifest_path.display().to_string())?;
    Ok(manifest_path)
}

#[cfg(not(any(unix, windows)))]
pub fn install(_browser: Browser, _extension_id: &str, _host_binary: &Path) -> io::Result<PathBuf> {
    Err(io::Error::other("native messaging host install is not implemented on this platform"))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn browser_parse_is_case_insensitive() {
        assert_eq!(Browser::parse("Chrome"), Some(Browser::Chrome));
        assert_eq!(Browser::parse("CHROMIUM"), Some(Browser::Chromium));
        assert_eq!(Browser::parse("Edge"), Some(Browser::Edge));
        assert_eq!(Browser::parse("BRAVE"), Some(Browser::Brave));
        assert_eq!(Browser::parse("Firefox"), Some(Browser::Firefox));
        assert_eq!(Browser::parse("nonsense"), None);
    }

    #[test]
    fn brave_manifest_uses_chrome_shape() {
        let bytes = manifest_json(Browser::Brave, HOST_NAME, Path::new("/usr/local/bin/windm-nmhost"), "abcexampleid").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["name"], HOST_NAME);
        assert_eq!(v["allowed_origins"][0], "chrome-extension://abcexampleid/");
        #[cfg(target_os = "linux")]
        assert!(user_manifest_dir(Browser::Brave).unwrap().ends_with(".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"));
    }

    #[test]
    fn manifest_json_has_expected_shape() {
        let bytes = manifest_json(Browser::Chrome, HOST_NAME, Path::new("/usr/local/bin/windm-nmhost"), "abcexampleid").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["name"], HOST_NAME);
        assert_eq!(v["type"], "stdio");
        assert_eq!(v["path"], "/usr/local/bin/windm-nmhost");
        assert_eq!(v["allowed_origins"][0], "chrome-extension://abcexampleid/");

        let ff = manifest_json(Browser::Firefox, HOST_NAME, Path::new("/usr/local/bin/windm-nmhost"), "windm@example.org").unwrap();
        let fv: serde_json::Value = serde_json::from_slice(&ff).unwrap();
        assert_eq!(fv["name"], HOST_NAME);
        assert_eq!(fv["type"], "stdio");
        assert_eq!(fv["path"], "/usr/local/bin/windm-nmhost");
        assert_eq!(fv["allowed_extensions"][0], "windm@example.org");
        assert!(fv.get("allowed_origins").is_none());
    }
}
