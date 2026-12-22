//! Settings that act on the OS itself:
//! - Start at login:
//!   - Windows: a value in the current user's Run key that starts WinDM hidden in the tray (`--tray`).
//!     https://learn.microsoft.com/windows/win32/setupapi/run-and-runonce-registry-keys
//!   - Linux: an XDG autostart desktop entry at `~/.config/autostart/windm.desktop`.
//! - Keep the PC awake: on Windows, while something downloads, a thread of its own tells Windows the system is needed
//!   (SetThreadExecutionState, ES_CONTINUOUS | ES_SYSTEM_REQUIRED; the screen may still turn off), and lets go again
//!   when nothing downloads. https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-setthreadexecutionstate

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const RUN_NAME: &str = "WinDM";
/// The argument that starts WinDM hidden (main.rs).
pub const TRAY_ARG: &str = "--tray";

/// Adds or removes the autostart entry. Called when the setting changes and at every start (the binary may have moved).
pub fn set_start_with_windows(on: bool) {
    #[cfg(windows)]
    {
        let Ok(exe) = std::env::current_exe() else { return };
        let mut cmd = std::process::Command::new("reg.exe");
        if on {
            cmd.args(["add", RUN_KEY, "/v", RUN_NAME, "/t", "REG_SZ", "/f", "/d"]).arg(format!("\"{}\" {TRAY_ARG}", exe.display()));
        } else {
            cmd.args(["delete", RUN_KEY, "/v", RUN_NAME, "/f"]);
        }
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let _ = cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    }
    #[cfg(target_os = "linux")]
    {
        let Some(cfg) = dirs::config_dir() else { return };
        let dir = cfg.join("autostart");
        let path = dir.join("windm.desktop");
        if !on {
            let _ = std::fs::remove_file(&path);
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let entry = desktop_entry(&exe);
        let _ = std::fs::write(&path, entry);
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = on;
}

#[cfg(any(target_os = "linux", test))]
fn desktop_entry(exe: &std::path::Path) -> String {
    // Quote the executable path per the XDG Desktop Entry Exec specification.
    let escaped = exe
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`")
        .replace('%', "%%");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=WinDM\n\
         Comment=Download manager\n\
         Exec=\"{escaped}\" {TRAY_ARG}\n\
         Icon=windm\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

/// Checks every 20 s whether to keep the PC awake; `busy` says whether something downloads and the setting is on.
pub fn spawn_keep_awake(busy: impl Fn() -> bool + Send + 'static) {
    std::thread::spawn(move || {
        let mut held = false;
        loop {
            let want = busy();
            if want != held {
                hold(want);
                held = want;
            }
            std::thread::sleep(std::time::Duration::from_secs(20));
        }
    });
}

#[cfg(windows)]
fn hold(on: bool) {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
    unsafe {
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}

#[cfg(target_os = "linux")]
fn hold(on: bool) {
    use std::sync::Mutex;
    static INHIBIT: Mutex<Option<std::process::Child>> = Mutex::new(None);
    let Ok(mut guard) = INHIBIT.lock() else { return };
    if on {
        if guard.is_some() {
            return;
        }
        if let Ok(child) = std::process::Command::new("systemd-inhibit")
            .args(["--what=sleep:idle", "--who=WinDM", "--why=Downloading files", "--mode=block", "sleep", "infinity"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            *guard = Some(child);
        }
    } else if let Some(mut child) = guard.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn hold(_on: bool) {}

#[cfg(test)]
mod tests {
    use super::desktop_entry;
    use std::path::Path;

    #[test]
    fn desktop_entry_quotes_and_escapes_exec_path() {
        let e = desktop_entry(Path::new("/opt/My \"App\"/$bin/windm"));
        assert!(e.contains("[Desktop Entry]"));
        assert!(e.contains("Exec=\"/opt/My \\\"App\\\"/\\$bin/windm\" --tray"));
        assert!(e.contains("X-GNOME-Autostart-enabled=true"));
    }
}
