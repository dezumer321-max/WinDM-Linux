//! First-run Linux environment setup assistant.
//! Detects the user's distro, display server, and package manager, reports
//! which required and recommended components are present or missing, and lets
//! the user install them in one click (managed video tools with no root, and
//! optional system packages via a single `pkexec` prompt).

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::engine::Shared;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistroFamily {
    Debian,
    Fedora,
    Arch,
    Suse,
    Other,
}

impl DistroFamily {
    pub fn as_str(self) -> &'static str {
        match self {
            DistroFamily::Debian => "debian",
            DistroFamily::Fedora => "fedora",
            DistroFamily::Arch => "arch",
            DistroFamily::Suse => "suse",
            DistroFamily::Other => "other",
        }
    }

    pub fn package_manager(self) -> Option<&'static str> {
        match self {
            DistroFamily::Debian => Some("apt-get"),
            DistroFamily::Fedora => Some("dnf"),
            DistroFamily::Arch => Some("pacman"),
            DistroFamily::Suse => Some("zypper"),
            DistroFamily::Other => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupItem {
    pub id: String,
    pub name: String,
    pub description: String,
    /// "required" | "recommended"
    pub level: &'static str,
    /// "managed" (WinDM downloads, no root) | "system" (distro package via pkexec) | "manual"
    pub kind: &'static str,
    pub installed: bool,
    pub can_auto_install: bool,
    pub package: Option<String>,
    pub command: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupReport {
    pub is_linux: bool,
    pub distro: String,
    pub distro_id: String,
    pub family: String,
    pub arch: String,
    pub session: String,
    pub package_manager: Option<String>,
    pub has_pkexec: bool,
    pub completed: bool,
    pub install_command: Option<String>,
    pub items: Vec<SetupItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInstallResult {
    pub report: SetupReport,
    pub installed_ids: Vec<String>,
    pub errors: Vec<String>,
}

fn marker_path() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("WinDM").join("linux-setup-done")
}

pub fn is_completed() -> bool {
    marker_path().is_file()
}

pub fn set_completed(done: bool) -> Result<(), String> {
    let p = marker_path();
    if done {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, "done\n").map_err(|e| e.to_string())
    } else if p.exists() {
        std::fs::remove_file(&p).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

/// Parses `/etc/os-release` content into `(pretty_name, id, family)`.
pub(crate) fn parse_os_release(content: &str) -> (String, String, DistroFamily) {
    let mut pretty = None;
    let mut name = None;
    let mut id = String::new();
    let mut id_like = String::new();
    for line in content.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
        match k.trim() {
            "PRETTY_NAME" => pretty = Some(val),
            "NAME" => name = Some(val),
            "ID" => id = val.to_ascii_lowercase(),
            "ID_LIKE" => id_like = val.to_ascii_lowercase(),
            _ => {}
        }
    }
    let display = pretty.or(name).unwrap_or_else(|| "Linux".to_string());
    let family = classify_family(&id, &id_like);
    (display, id, family)
}

pub(crate) fn classify_family(id: &str, id_like: &str) -> DistroFamily {
    let tokens = format!("{id} {id_like}");
    if tokens.split_whitespace().any(|t| matches!(t, "debian" | "ubuntu" | "linuxmint" | "pop" | "elementary" | "zorin" | "kali" | "raspbian")) {
        DistroFamily::Debian
    } else if tokens.split_whitespace().any(|t| matches!(t, "fedora" | "rhel" | "centos" | "rocky" | "almalinux" | "nobara" | "bazzite")) {
        DistroFamily::Fedora
    } else if tokens.split_whitespace().any(|t| matches!(t, "arch" | "manjaro" | "endeavouros" | "garuda" | "cachyos")) {
        DistroFamily::Arch
    } else if tokens.split_whitespace().any(|t| matches!(t, "suse" | "opensuse" | "opensuse-tumbleweed" | "opensuse-leap" | "sles")) {
        DistroFamily::Suse
    } else {
        DistroFamily::Other
    }
}

fn pkg_for(family: DistroFamily, logical: &str) -> Option<&'static str> {
    match (family, logical) {
        (DistroFamily::Debian, "xz") => Some("xz-utils"),
        (DistroFamily::Fedora, "xz") => Some("xz"),
        (DistroFamily::Arch, "xz") => Some("xz"),
        (DistroFamily::Suse, "xz") => Some("xz"),

        (DistroFamily::Debian, "tar") => Some("tar"),
        (DistroFamily::Fedora, "tar") => Some("tar"),
        (DistroFamily::Arch, "tar") => Some("tar"),
        (DistroFamily::Suse, "tar") => Some("tar"),

        (DistroFamily::Debian, "xclip") => Some("xclip"),
        (DistroFamily::Fedora, "xclip") => Some("xclip"),
        (DistroFamily::Arch, "xclip") => Some("xclip"),
        (DistroFamily::Suse, "xclip") => Some("xclip"),

        (DistroFamily::Debian, "wl-clipboard") => Some("wl-clipboard"),
        (DistroFamily::Fedora, "wl-clipboard") => Some("wl-clipboard"),
        (DistroFamily::Arch, "wl-clipboard") => Some("wl-clipboard"),
        (DistroFamily::Suse, "wl-clipboard") => Some("wl-clipboard"),

        (DistroFamily::Debian, "appindicator") => Some("libayatana-appindicator3-1"),
        (DistroFamily::Fedora, "appindicator") => Some("libayatana-appindicator-gtk3"),
        (DistroFamily::Arch, "appindicator") => Some("libayatana-appindicator"),
        (DistroFamily::Suse, "appindicator") => Some("libayatana-appindicator3-1"),

        (DistroFamily::Debian, "chromium") => Some("chromium"),
        (DistroFamily::Fedora, "chromium") => Some("chromium"),
        (DistroFamily::Arch, "chromium") => Some("chromium"),
        (DistroFamily::Suse, "chromium") => Some("chromium"),

        _ => None,
    }
}

pub(crate) fn install_args(family: DistroFamily, packages: &[String]) -> Option<Vec<String>> {
    if packages.is_empty() {
        return None;
    }
    let mut args: Vec<String> = match family {
        DistroFamily::Debian => vec!["apt-get".into(), "install".into(), "-y".into()],
        DistroFamily::Fedora => vec!["dnf".into(), "install".into(), "-y".into()],
        DistroFamily::Arch => vec!["pacman".into(), "-S".into(), "--noconfirm".into(), "--needed".into()],
        DistroFamily::Suse => vec!["zypper".into(), "--non-interactive".into(), "install".into()],
        DistroFamily::Other => return None,
    };
    args.extend(packages.iter().cloned());
    Some(args)
}

fn format_cmd(args: &[String]) -> String {
    format!("sudo {}", args.join(" "))
}

fn cmd_exists(bin: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join(bin).is_file()))
}

fn detect_browser() -> bool {
    let names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
        "microsoft-edge-stable",
        "brave-browser",
    ];
    names.iter().any(|n| cmd_exists(n))
}

fn detect_appindicator() -> bool {
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("ldconfig").arg("-p").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            if text.contains("libayatana-appindicator3.so.1") || text.contains("libappindicator3.so.1") {
                return true;
            }
        }
        [
            "/usr/lib/x86_64-linux-gnu/libayatana-appindicator3.so.1",
            "/usr/lib/aarch64-linux-gnu/libayatana-appindicator3.so.1",
            "/usr/lib64/libayatana-appindicator3.so.1",
            "/usr/lib/libayatana-appindicator3.so.1",
            "/usr/lib/x86_64-linux-gnu/libappindicator3.so.1",
        ]
        .iter()
        .any(|p| std::path::Path::new(p).exists())
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

fn detect_session() -> &'static str {
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"))
    {
        "wayland"
    } else {
        "x11"
    }
}

fn detect_distro() -> (String, String, DistroFamily) {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    parse_os_release(&text)
}

fn detect_pm(family: DistroFamily) -> (DistroFamily, Option<&'static str>) {
    if let Some(pm) = family.package_manager() {
        if cmd_exists(pm) {
            return (family, Some(pm));
        }
    }
    for (f, pm) in [
        (DistroFamily::Debian, "apt-get"),
        (DistroFamily::Fedora, "dnf"),
        (DistroFamily::Arch, "pacman"),
        (DistroFamily::Suse, "zypper"),
    ] {
        if cmd_exists(pm) {
            return (f, Some(pm));
        }
    }
    (family, None)
}

pub fn build_report() -> SetupReport {
    if !cfg!(target_os = "linux") {
        return SetupReport {
            is_linux: false,
            distro: std::env::consts::OS.to_string(),
            distro_id: std::env::consts::OS.to_string(),
            family: "other".into(),
            arch: std::env::consts::ARCH.to_string(),
            session: String::new(),
            package_manager: None,
            has_pkexec: false,
            completed: true,
            install_command: None,
            items: Vec::new(),
        };
    }

    let (distro, distro_id, parsed_family) = detect_distro();
    let (family, pm) = detect_pm(parsed_family);
    let session = detect_session();
    let has_pkexec = cmd_exists("pkexec");
    let has_pm = pm.is_some();

    let make_sys = |id: &str, name: &str, desc: &str, level: &'static str, logical: &str, installed: bool| {
        let pkg = pkg_for(family, logical).map(str::to_string);
        let cmd = pkg.as_ref().and_then(|p| install_args(family, std::slice::from_ref(p))).map(|a| format_cmd(&a));
        SetupItem {
            id: id.into(),
            name: name.into(),
            description: desc.into(),
            level,
            kind: "system",
            installed,
            can_auto_install: !installed && has_pm && has_pkexec && pkg.is_some(),
            package: pkg,
            command: cmd,
        }
    };

    let make_managed = |id: &str, name: &str, desc: &str, tool: crate::tools::Tool| SetupItem {
        id: id.into(),
        name: name.into(),
        description: desc.into(),
        level: "required",
        kind: "managed",
        installed: crate::tools::exe(tool).is_some(),
        can_auto_install: crate::tools::exe(tool).is_none(),
        package: None,
        command: None,
    };

    let clip_logical = if session == "wayland" { "wl-clipboard" } else { "xclip" };
    let clip_installed = if session == "wayland" { cmd_exists("wl-copy") } else { cmd_exists("xclip") };
    let clip_name = if session == "wayland" { "Wayland clipboard helper (wl-clipboard)" } else { "X11 clipboard helper (xclip)" };

    let host_status = crate::browserhost::build_status(None);
    let host_installed = !host_status.detected_browsers.is_empty()
        && host_status.registered_browsers.len() >= host_status.detected_browsers.len();
    let host_desc = if host_status.detected_browsers.is_empty() {
        "No supported browser detected yet (Chrome, Chromium, Edge, Brave, Firefox).".to_string()
    } else if host_installed {
        format!("Connected for: {}.", host_status.registered_browsers.join(", "))
    } else {
        format!("Registers windm-nmhost for: {} (no password needed).", host_status.detected_browsers.join(", "))
    };
    let items = vec![
        make_managed("yt-dlp", "yt-dlp video engine", "Reads and downloads video/audio from YouTube and 1,000+ sites (no root needed).", crate::tools::Tool::YtDlp),
        make_managed("deno", "Deno JavaScript runtime", "Required by yt-dlp for YouTube downloads (no root needed).", crate::tools::Tool::Deno),
        make_managed("ffmpeg", "FFmpeg & ffprobe", "Merges high-quality video/audio streams and converts music (no root needed).", crate::tools::Tool::Ffmpeg),
        SetupItem {
            id: "browser-host".into(),
            name: "Browser helper (native messaging)".into(),
            description: host_desc,
            level: "recommended",
            kind: "managed",
            installed: host_installed,
            can_auto_install: !host_installed && host_status.host_found && !host_status.detected_browsers.is_empty(),
            package: None,
            command: None,
        },
        make_sys("tar", "tar archiver", "Used to unpack WinDM's downloaded FFmpeg archive.", "required", "tar", cmd_exists("tar")),
        make_sys("xz", "XZ decompression (xz)", "Used with tar to unpack FFmpeg .tar.xz downloads.", "required", "xz", cmd_exists("xz")),
        make_sys("appindicator", "System tray library", "Enables the WinDM icon and menu in your desktop tray panel.", "recommended", "appindicator", detect_appindicator()),
        make_sys("clipboard", clip_name, "Lets WinDM copy downloaded files/GIFs directly to your clipboard.", "recommended", clip_logical, clip_installed),
        make_sys("browser", "Chromium-based browser", "Optional: used for headless Page Capture (PDF/MHTML) and SVG Grabber.", "recommended", "chromium", detect_browser()),
    ];

    let missing_sys_pkgs: Vec<String> = items
        .iter()
        .filter(|i| !i.installed && i.kind == "system")
        .filter_map(|i| i.package.clone())
        .collect();
    let install_command = install_args(family, &missing_sys_pkgs).map(|a| format_cmd(&a));

    SetupReport {
        is_linux: true,
        distro,
        distro_id,
        family: family.as_str().to_string(),
        arch: std::env::consts::ARCH.to_string(),
        session: session.to_string(),
        package_manager: pm.map(str::to_string),
        has_pkexec,
        completed: is_completed(),
        install_command,
        items,
    }
}

#[tauri::command]
pub async fn linux_setup_status() -> SetupReport {
    tauri::async_runtime::spawn_blocking(build_report)
        .await
        .unwrap_or_else(|_| build_report())
}

#[tauri::command]
pub async fn linux_setup_done(done: bool) -> Result<(), String> {
    set_completed(done)
}

#[tauri::command]
pub async fn linux_setup_install(_app: AppHandle, engine: State<'_, Shared>, ids: Vec<String>) -> Result<SetupInstallResult, String> {
    let report = build_report();
    if !report.is_linux {
        return Ok(SetupInstallResult { report, installed_ids: Vec::new(), errors: Vec::new() });
    }

    let wanted: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut managed_tools = Vec::new();
    let mut sys_pkgs = Vec::new();
    let mut installed_ids = Vec::new();
    let mut errors = Vec::new();

    for item in &report.items {
        if item.installed || !wanted.contains(item.id.as_str()) {
            continue;
        }
        match item.kind {
            "managed" => match item.id.as_str() {
                "yt-dlp" => managed_tools.push((item.id.clone(), crate::tools::Tool::YtDlp)),
                "deno" => managed_tools.push((item.id.clone(), crate::tools::Tool::Deno)),
                "ffmpeg" => managed_tools.push((item.id.clone(), crate::tools::Tool::Ffmpeg)),
                "browser-host" => match crate::browserhost::register_detected(Some(&_app)) {
                    Ok(_) => installed_ids.push(item.id.clone()),
                    Err(e) => errors.push(format!("Browser helper: {e}")),
                },
                _ => {}
            },
            "system" => {
                if let Some(pkg) = &item.package {
                    sys_pkgs.push((item.id.clone(), pkg.clone()));
                }
            }
            _ => {}
        }
    }

    // 1. Install selected system packages in a SINGLE pkexec prompt (like Windows UAC).
    if !sys_pkgs.is_empty() {
        let (_, _, parsed_family) = detect_distro();
        let (family, _pm) = detect_pm(parsed_family);
        let pkgs: Vec<String> = sys_pkgs.iter().map(|(_, p)| p.clone()).collect();
        if let Some(args) = install_args(family, &pkgs) {
            if !cmd_exists("pkexec") {
                errors.push(format!("Graphical password prompt (pkexec) isn't available. Run in a terminal: {}", format_cmd(&args)));
            } else {
                let mut cmd = tokio::process::Command::new("pkexec");
                cmd.args(&args);
                match cmd.output().await {
                    Ok(out) if out.status.success() => {
                        for (id, _) in &sys_pkgs {
                            installed_ids.push(id.clone());
                        }
                    }
                    Ok(out) => {
                        let code = out.status.code().unwrap_or(-1);
                        if code == 126 || code == 127 {
                            errors.push("Permission prompt was cancelled.".into());
                        } else {
                            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                            errors.push(if err.is_empty() { format!("Package install exited with status {code}.") } else { err });
                        }
                    }
                    Err(e) => errors.push(format!("Couldn't start pkexec: {e}")),
                }
            }
        } else {
            errors.push("Couldn't detect a supported package manager on this Linux distro.".into());
        }
    }

    // 2. Download selected WinDM-managed video tools (no root needed).
    for (id, tool) in managed_tools {
        match engine.ensure_tools(&[tool], None).await {
            Ok(()) => installed_ids.push(id),
            Err(e) => errors.push(format!("{}: {e}", tool.label())),
        }
    }

    let fresh = tauri::async_runtime::spawn_blocking(build_report).await.unwrap_or_else(|_| build_report());
    Ok(SetupInstallResult { report: fresh, installed_ids, errors })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_os_release_for_major_distros() {
        let mint = "NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\nPRETTY_NAME=\"Linux Mint 22.3\"\n";
        let (pretty, id, fam) = parse_os_release(mint);
        assert_eq!(pretty, "Linux Mint 22.3");
        assert_eq!(id, "linuxmint");
        assert_eq!(fam, DistroFamily::Debian);

        let fedora = "NAME=\"Fedora Linux\"\nID=fedora\nPRETTY_NAME=\"Fedora Linux 41 (Workstation Edition)\"\n";
        assert_eq!(parse_os_release(fedora).2, DistroFamily::Fedora);

        let arch = "NAME=\"EndeavourOS\"\nID=endeavouros\nID_LIKE=arch\nPRETTY_NAME=\"EndeavourOS\"\n";
        assert_eq!(parse_os_release(arch).2, DistroFamily::Arch);

        let suse = "NAME=\"openSUSE Tumbleweed\"\nID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n";
        assert_eq!(parse_os_release(suse).2, DistroFamily::Suse);

        let unknown = "NAME=\"CustomOS\"\nID=customos\n";
        assert_eq!(parse_os_release(unknown).2, DistroFamily::Other);
    }

    #[test]
    fn builds_correct_package_commands() {
        let pkgs = vec!["xz-utils".to_string(), "xclip".to_string()];
        assert_eq!(install_args(DistroFamily::Debian, &pkgs).unwrap(), vec!["apt-get", "install", "-y", "xz-utils", "xclip"]);
        assert_eq!(install_args(DistroFamily::Fedora, &pkgs).unwrap(), vec!["dnf", "install", "-y", "xz-utils", "xclip"]);
        assert_eq!(install_args(DistroFamily::Arch, &pkgs).unwrap(), vec!["pacman", "-S", "--noconfirm", "--needed", "xz-utils", "xclip"]);
        assert_eq!(install_args(DistroFamily::Suse, &pkgs).unwrap(), vec!["zypper", "--non-interactive", "install", "xz-utils", "xclip"]);
        assert!(install_args(DistroFamily::Other, &pkgs).is_none());
        assert!(install_args(DistroFamily::Debian, &[]).is_none());
    }
}
