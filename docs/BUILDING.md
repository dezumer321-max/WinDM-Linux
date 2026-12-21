# Building WinDM from source

WinDM builds on Linux (x64) and Windows 10 / 11 (x64).

## Linux

### What you need

- [Rust](https://www.rust-lang.org/tools/install) (stable)
- [Node.js](https://nodejs.org) 20 or newer
- Tauri v2 system libraries (on Ubuntu / Debian):

```bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  patchelf \
  libssl-dev \
  pkg-config \
  build-essential \
  curl \
  wget \
  file \
  libxdo-dev \
  rpm
```

You do **not** need to install `yt-dlp`, `Deno`, or `FFmpeg` manually: WinDM automatically downloads, SHA-256-verifies, and updates them in `~/.local/share/WinDM/tools/` on first use. (Note: Ubuntu 24.04 / Linux Mint 22+ require `libayatana-appindicator3-dev` above — the older `libappindicator3-dev` conflicts with `libayatana-appindicator3-1`.)

### Build the browser helper

`windm/src-tauri/tauri.linux.conf.json` bundles `target/release/windm-nmhost` directly. Build it once (and again when `windm-nmhost/` changes) from the repository root:

```bash
cargo build --release -p windm-nmhost
```

### Run it while developing

```bash
cd windm
npm ci
npx tauri dev
```

### Run the tests

```bash
cargo test -p windm-core
cargo test -p windm --bin windm
```

### Build Linux packages (`.AppImage`, `.deb`, `.rpm`)

After building `windm-nmhost`, run from the repository root:

```bash
cd windm
npm ci
APPIMAGE_EXTRACT_AND_RUN=1 npx tauri build --bundles deb,rpm,appimage
```

The built packages are placed under:

- `target/release/bundle/appimage/*.AppImage`
- `target/release/bundle/deb/*.deb`
- `target/release/bundle/rpm/*.rpm`

### Install

- **Debian / Ubuntu:** `sudo apt install ./target/release/bundle/deb/WinDM_*.deb`
- **Fedora / openSUSE / RHEL:** `sudo dnf install ./target/release/bundle/rpm/WinDM_*.rpm`
- **AppImage (any distro):** `chmod +x WinDM_*.AppImage && ./WinDM_*.AppImage`

---

## Windows

### What you need

- [Rust](https://www.rust-lang.org/tools/install) (stable, MSVC toolchain)
- [Node.js](https://nodejs.org) 20 or newer
- [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) and WebView2 (already on
  Windows 11) — see [Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/)

## First: the browser helper

The app bundles the small browser helper (`windm-nmhost.exe`) and expects it in
`target\x86_64-pc-windows-gnu\release\`. Build it once (and again when `windm-nmhost/` changes), from the repository
root in PowerShell:

```powershell
cargo build --release -p windm-nmhost; New-Item -ItemType Directory -Force target\x86_64-pc-windows-gnu\release | Out-Null; Copy-Item target\release\windm-nmhost.exe target\x86_64-pc-windows-gnu\release\
```

## Run it while developing

```powershell
cd windm
npm install
npx tauri dev
```

## Run the tests

```powershell
cargo test -p windm-core
cargo test -p windm --bin windm
```

## Build the installer

After the browser helper (above), from the repository root, in PowerShell:

```powershell
cd windm; npm install; npm run build; npx tauri build; cd ..
```

That makes the plain installer `target\release\bundle\nsis\WinDM_<version>_x64-setup.exe`. To wrap it in the small
setup window (`WinDM-Setup.exe`):

```powershell
$env:WINDM_INSTALLER = "$PWD\target\release\bundle\nsis\WinDM_<version>_x64-setup.exe"; cargo build --release -p windm-setup
```

The result is `target\release\WinDM-Setup.exe`.

## The browser add-on

`extension-chrome/` is the add-on as it ships; the installer copies it next to WinDM. To try changes, load the folder
with **Load unpacked** in `edge://extensions` or `chrome://extensions` (Developer mode on).
