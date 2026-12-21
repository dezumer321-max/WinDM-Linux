# Changelog

All notable changes to **WinDM-Linux** are documented in this file.

## [Unreleased] — Initial Linux Port

### Added
- **Linux packaging (`.AppImage`, `.deb`, `.rpm`)**
  - Added Linux Tauri configuration (`windm/src-tauri/tauri.linux.conf.json`) targeting `deb`, `rpm`, and `appimage`, bundling the native-messaging helper (`target/release/windm-nmhost`) and browser extension assets.
  - Updated Linux window settings (`transparent: false`, no Windows-only `windowEffects`) for clean WebKitGTK rendering.
- **GitHub Actions CI/CD**
  - Updated [`.github/workflows/ci.yml`](.github/workflows/ci.yml) to build and test on `ubuntu-latest` (frontend, `windm-nmhost`, `windm-core` tests, and `windm` tests) alongside the existing `windows-latest` check.
  - Updated [`.github/workflows/release.yml`](.github/workflows/release.yml) to build `.AppImage`, `.deb`, and `.rpm` bundles on `ubuntu-latest` with `SHA256SUMS.txt`, upload workflow artifacts, and attach release assets on `v*` tags. The Windows installer job remains available via manual `workflow_dispatch` (`build_windows: true`).
- **Linux backend adaptations**
  - Native Linux platform implementations for autostart (`~/.config/autostart/windm.desktop`), system font enumeration (`fc-list`), clipboard file copy (`wl-copy` / `xclip`), power actions (`systemctl suspend` / `systemctl poweroff`), OS version detection (`/etc/os-release`), `~/Downloads` fallback, browser discovery, and native messaging host installation (including Firefox support).
- **Linux UI adaptations**
  - Platform-aware copy when `state.platform === "linux"` across Settings, Font picker, Download window, Video tools notice, Scheduler, SVG Grabber, and main window countdown text (keeping Windows copy and behavior unchanged).
  - Examples include `"A download manager for Linux"`, `"Start at login"`, `"Desktop notifications"`, `"Show it in file manager"`, `"Keep the computer awake"`, `"Use system setting"`, Linux browser add-on wording (Chrome, Chromium, and Edge), Linux file-type placeholder (`zip, AppImage, deb, mp4, pdf`), accurate Linux proxy-password status note, and `apt`/`dnf`/`pacman` hints for `yt-dlp` and `FFmpeg`.
- **Documentation**
  - Added Linux prerequisites, build, test, and install instructions to [`docs/BUILDING.md`](docs/BUILDING.md).
  - Added Linux package notes and install overview to [`README.md`](README.md).
