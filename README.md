<p align="center">
  <img src="docs/images/readme-hero.png" width="100%" alt="WinDM: Download anything, from anywhere. Files, videos, music and torrents in one fast queue. No accounts, no ads, nothing to set up.">
</p>

<p align="center">
  <strong>Free and open source</strong> · Linux (<code>.deb</code>, <code>.rpm</code>, <code>.AppImage</code>) &amp; Windows 11 ·
  <a href="https://github.com/dezumer321-max/WinDM-Linux/releases/latest"><strong>Linux Releases</strong></a> ·
  <a href="#install">Install guide</a>
</p>

<br>

<p align="center">
  <img src="docs/images/readme-sites.png" width="100%" alt="Paste a link. That's it. Videos and music from YouTube, X, Instagram, Reddit, Facebook, TikTok, Twitch, Spotify and many more.">
</p>

<p align="center">
  <img src="docs/images/readme-features.png" width="100%" alt="Everything in one app: video or audio, see the speed, torrents, grab a website, edit SVG, songs with covers, custom themes, sounds and moving icons, scheduler.">
</p>

## Install

### Linux

**Option 1 — One-command guided installer (recommended):** detects your distro (`apt`/`dnf`/`pacman`/`zypper`), CPU architecture (`x86_64`/`aarch64`), and display session (`X11`/`Wayland`), shows which components are **required** or **recommended**, asks `[Y/n]` before installing them, verifies `SHA256SUMS.txt`, and installs the right package (`.deb`, `.rpm`, or `.AppImage` + desktop entry):

```bash
curl -fsSL https://github.com/dezumer321-max/WinDM-Linux/releases/latest/download/install-linux.sh -o /tmp/install-windm.sh && bash /tmp/install-windm.sh
```

*(Preview without making any changes: `bash /tmp/install-windm.sh --check` or `--dry-run`.)*

**Option 2 — Install a package from [Releases](https://github.com/dezumer321-max/WinDM-Linux/releases/latest) directly:**

- **`.deb`** (Ubuntu, Debian, Mint, Pop!\_OS): `sudo apt install ./WinDM_*.deb`
- **`.rpm`** (Fedora, RHEL, openSUSE): `sudo dnf install ./WinDM_*.rpm`
- **`.AppImage`** (portable, any distro): `chmod +x WinDM_*.AppImage && ./WinDM_*.AppImage`

Each release also includes `SHA256SUMS.txt` and `install-linux.sh`.

**Built-in Setup Assistant:** On first launch (for `.deb`, `.rpm`, `.AppImage`, or source builds), WinDM checks your system and automatically downloads, SHA-256-verifies, and updates `yt-dlp`, `Deno`, and `FFmpeg`/`ffprobe` into `~/.local/share/WinDM/tools/` (no root needed, and unaffected by older distro packages). Optional system helpers (tray library, `xclip`/`wl-clipboard`, Chromium browser) can be installed with a single permission prompt. Re-open it anytime in **Settings › Video tools › System setup**.

### Windows

<p align="center">
  <img src="docs/images/readme-windows-warning.png" width="100%" alt="Windows will warn you. That's expected. WinDM isn't code-signed yet. Step 1: click More info. Step 2: click Run anyway.">
</p>

1. Download **WinDM-Setup.exe** below and run it.
2. Windows says "Windows protected your PC": click **More info**, then **Run anyway**. WinDM isn't code-signed yet, so
   Windows doesn't know who made it.
3. The setup installs WinDM, connects the browser helper and starts WinDM.

### Add it to your browser

<p align="center">
  <img src="docs/images/readme-browser-addon.png" width="100%" alt="Add it to your browser: 1. In WinDM, Settings › Browser › Open folder. 2. In Edge, open edge://extensions and turn on Developer mode. 3. Click Load unpacked and pick that folder.">
</p>

1. In WinDM: **Settings › Browser › Open folder**.
2. In Chrome/Chromium open `chrome://extensions` (Edge: `edge://extensions`) and turn on **Developer mode**.
3. Click **Load unpacked** and pick that folder.

To remove WinDM:
- **Linux:** `sudo apt remove windm` (`.deb`), `sudo dnf remove windm` (`.rpm`), or delete the `.AppImage` file.
- **Windows:** **Windows Settings › Apps › Installed apps › WinDM**.

Your downloaded files stay where they are.

## Download

### Linux releases (`dezumer321-max/WinDM-Linux`)

Download the latest Linux packages from [GitHub Releases](https://github.com/dezumer321-max/WinDM-Linux/releases/latest):

| File | Distro / Use |
|---|---|
| `install-linux.sh` | Guided interactive installer (checks distro + required/recommended deps) |
| `WinDM_*.deb` | Ubuntu, Debian, Linux Mint, Pop!\_OS (`depends`: `tar`, `xz-utils`; `recommends`: tray, `xclip`, `wl-clipboard`) |
| `WinDM_*.rpm` | Fedora, RHEL, openSUSE (`depends`: `tar`, `xz`; `recommends`: tray, `xclip`, `wl-clipboard`) |
| `WinDM_*.AppImage` | Portable executable for any Linux distro |
| `SHA256SUMS.txt` | SHA-256 checksums for verifying downloads |

### Upstream Windows releases (`hsn00007/WinDM`)

| Version | What's new | Released | |
|---|---|---|---|
| **WinDM 1.9.41** | Windows open at their final size; new windows no longer open on top of each other | 4&nbsp;Dec&nbsp;2026 | [<img src="docs/images/btn-download-latest.png" height="33" alt="Download WinDM 1.9.41">](https://github.com/hsn00007/WinDM/releases/download/v1.9.41/WinDM-Setup.exe) |
| **WinDM 1.9.40** | Download video works on many more sites | 3&nbsp;Dec&nbsp;2026 | [<img src="docs/images/btn-download.png" height="35" alt="Download WinDM 1.9.40">](https://github.com/hsn00007/WinDM/releases/download/v1.9.40/WinDM-Setup.exe) |
| **WinDM 1.9.37** | Clear messages instead of an empty window | 1&nbsp;Dec&nbsp;2026 | [<img src="docs/images/btn-download.png" height="35" alt="Download WinDM 1.9.37">](https://github.com/hsn00007/WinDM/releases/download/v1.9.37/WinDM-Setup.exe) |
| **WinDM 1.9.36** | Installs on any Windows PC; video tools no longer start over | 1&nbsp;Dec&nbsp;2026 | [<img src="docs/images/btn-download.png" height="35" alt="Download WinDM 1.9.36">](https://github.com/hsn00007/WinDM/releases/download/v1.9.36/WinDM-Setup.exe) |

[All Linux versions →](https://github.com/dezumer321-max/WinDM-Linux/releases)

## Privacy

WinDM has no accounts and sends nothing to its developers. For a download your browser hands over, the add-on gives
WinDM that site's cookies, referrer and browser name, so the file downloads the way it would in the browser; WinDM
keeps them with that download (encrypted via Windows DPAPI on Windows) and deletes them when it's done.

Once a day WinDM asks this repository's latest release whether there's a new version (a plain download of
`latest.json` from GitHub; nothing about you is sent). Updates are signed, and WinDM installs only a file whose
signature matches.

## Code signing policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

- Only WinDM's own programs are signed (`WinDM-Setup.exe` and the installer it contains), built by this repository's
  [release build](.github/workflows/release.yml) on GitHub from the code you see here. Nothing built on a personal PC is
  signed, and no other project's files are signed with WinDM's certificate.
- **Committers and reviewers:** [hsn00007](https://github.com/hsn00007). A change from anyone else is reviewed by a
  committer before it is merged.
- **Approvers:** [hsn00007](https://github.com/hsn00007). Every release is approved by hand before it is signed.
- **Privacy:** this program will not transfer any information to other networked systems unless specifically requested
  by the user or the person installing or operating it (see [Privacy](#privacy) for the downloads you start and the
  daily update check).

## Project layout

| Folder | What it is |
|---|---|
| `install-linux.sh` | Guided interactive Linux installer (distro detection, dep checks, checksum-verified install) |
| `windm/` | The app: [Tauri 2](https://v2.tauri.app) + React + TypeScript (`src/`), Rust backend (`src-tauri/`) |
| `windm-core/` | The download engine: segmented, resumable HTTP, speed limiter, local control port |
| `windm-nmhost/` | Native-messaging helper between the browser add-on and the running app |
| `windm-setup/` | The small setup window (`WinDM-Setup.exe`) that runs the installer |
| `extension-chrome/` | The browser add-on (Manifest V3, Edge and Chrome) |

Build it yourself: [docs/BUILDING.md](docs/BUILDING.md).

## Contributing

Bug reports and ideas are welcome in [Issues](../../issues). See [CONTRIBUTING.md](CONTRIBUTING.md) and, for security
problems, [SECURITY.md](SECURITY.md).

## Licence

WinDM is released under the [MIT licence](LICENSE). It is built on open-source libraries listed with their licences
in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Thanks to [Animate UI](https://animate-ui.com) for WinDM's switches, menus, dialogs and pop-ups. Site logos on this
page: [Simple Icons](https://simpleicons.org) (CC0); icons: [Hugeicons](https://hugeicons.com) free set (MIT).
