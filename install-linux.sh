#!/usr/bin/env bash
# Universal interactive installer for WinDM-Linux.
# Detects the Linux distro, CPU architecture, display server, and package manager,
# reports required and recommended dependencies, asks before installing them, and
# installs the matching WinDM release package (.deb, .rpm, or .AppImage).
#
# Usage:
#   ./install-linux.sh              # Interactive check + dependency install + app install
#   ./install-linux.sh --check      # Report system status and missing packages only
#   ./install-linux.sh --dry-run    # Show exact commands without modifying the system
#   ./install-linux.sh --yes        # Auto-confirm required & recommended installs
#   ./install-linux.sh --version v1.9.41

set -euo pipefail

REPO="${WINDM_REPO:-dezumer321-max/WinDM-Linux}"
MODE="install"
ASSUME_YES=0
VERSION=""

while [ $# -gt 0 ]; do
  case "$1" in
    --check) MODE="check" ;;
    --dry-run) MODE="dry-run" ;;
    --yes|-y) ASSUME_YES=1 ;;
    --version)
      VERSION="${2:-}"
      shift
      ;;
    --help|-h)
      sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
  shift
done

if [ "$(uname -s)" != "Linux" ]; then
  echo "This installer is for Linux only." >&2
  exit 1
fi

# ------------------------------------------------------------------ detection
DISTRO="Linux"
DISTRO_ID=""
ID_LIKE=""
if [ -r /etc/os-release ]; then
  # shellcheck disable=SC1091
  . /etc/os-release
  DISTRO="${PRETTY_NAME:-${NAME:-Linux}}"
  DISTRO_ID="$(printf '%s' "${ID:-}" | tr '[:upper:]' '[:lower:]')"
  ID_LIKE="$(printf '%s' "${ID_LIKE:-}" | tr '[:upper:]' '[:lower:]')"
fi

ARCH="$(uname -m)"
case "$ARCH" in
  x86_64|amd64) ARCH="x86_64" ;;
  aarch64|arm64) ARCH="aarch64" ;;
  *)
    echo "Warning: architecture '$ARCH' may not have prebuilt release packages." >&2
    ;;
esac

SESSION="x11"
if [ -n "${WAYLAND_DISPLAY:-}" ] || [ "${XDG_SESSION_TYPE:-}" = "wayland" ]; then
  SESSION="wayland"
fi

TOKENS=" $DISTRO_ID $ID_LIKE "
FAMILY="other"
for t in debian ubuntu linuxmint pop elementary zorin kali raspbian; do
  case "$TOKENS" in *" $t "*) FAMILY="debian"; break ;; esac
done
if [ "$FAMILY" = "other" ]; then
  for t in fedora rhel centos rocky almalinux nobara bazzite; do
    case "$TOKENS" in *" $t "*) FAMILY="fedora"; break ;; esac
  done
fi
if [ "$FAMILY" = "other" ]; then
  for t in arch manjaro endeavouros garuda cachyos; do
    case "$TOKENS" in *" $t "*) FAMILY="arch"; break ;; esac
  done
fi
if [ "$FAMILY" = "other" ]; then
  for t in suse opensuse opensuse-tumbleweed opensuse-leap sles; do
    case "$TOKENS" in *" $t "*) FAMILY="suse"; break ;; esac
  done
fi

PM=""
if command -v apt-get >/dev/null 2>&1; then PM="apt-get"
elif command -v dnf >/dev/null 2>&1; then PM="dnf"
elif command -v pacman >/dev/null 2>&1; then PM="pacman"
elif command -v zypper >/dev/null 2>&1; then PM="zypper"
fi

pkg_name() {
  case "$FAMILY:$1" in
    debian:xz) echo "xz-utils" ;;
    *:xz) echo "xz" ;;
    *:tar) echo "tar" ;;
    *:xclip) echo "xclip" ;;
    *:wl-clipboard) echo "wl-clipboard" ;;
    debian:appindicator) echo "libayatana-appindicator3-1" ;;
    fedora:appindicator) echo "libayatana-appindicator-gtk3" ;;
    arch:appindicator) echo "libayatana-appindicator" ;;
    suse:appindicator) echo "libayatana-appindicator3-1" ;;
    *:curl) echo "curl" ;;
    *:chromium) echo "chromium" ;;
    *) echo "" ;;
  esac
}

install_cmd_prefix() {
  case "$PM" in
    apt-get) echo "sudo apt-get install -y" ;;
    dnf) echo "sudo dnf install -y" ;;
    pacman) echo "sudo pacman -S --noconfirm --needed" ;;
    zypper) echo "sudo zypper --non-interactive install" ;;
    *) echo "" ;;
  esac
}

has_appindicator() {
  if command -v ldconfig >/dev/null 2>&1 && ldconfig -p 2>/dev/null | grep -qE 'lib(ayatana-)?appindicator3\.so\.1'; then
    return 0
  fi
  for p in \
    /usr/lib/x86_64-linux-gnu/libayatana-appindicator3.so.1 \
    /usr/lib/aarch64-linux-gnu/libayatana-appindicator3.so.1 \
    /usr/lib64/libayatana-appindicator3.so.1 \
    /usr/lib/libayatana-appindicator3.so.1 \
    /usr/lib/x86_64-linux-gnu/libappindicator3.so.1; do
    [ -e "$p" ] && return 0
  done
  return 1
}

has_browser() {
  for b in google-chrome google-chrome-stable chromium chromium-browser microsoft-edge microsoft-edge-stable brave-browser; do
    command -v "$b" >/dev/null 2>&1 && return 0
  done
  return 1
}

confirm() {
  local prompt="$1"
  if [ "$ASSUME_YES" = "1" ]; then
    return 0
  fi
  if [ -t 0 ]; then
    read -r -p "$prompt [Y/n] " ans
  elif [ -r /dev/tty ]; then
    read -r -p "$prompt [Y/n] " ans </dev/tty
  else
    return 1
  fi
  case "${ans:-Y}" in
    [Yy]*) return 0 ;;
    *) return 1 ;;
  esac
}

# ------------------------------------------------------------------ report
REQ_PKGS=()
REC_PKGS=()

echo ""
echo "WinDM-Linux Setup"
echo "================="
echo "  Distro:          $DISTRO ($FAMILY)"
echo "  Architecture:    $ARCH"
echo "  Display session: $SESSION"
echo "  Package manager: ${PM:-none detected}"
echo ""
echo "Checking required components:"

check_req() {
  local label="$1" ok="$2" logical="$3"
  if [ "$ok" = "1" ]; then
    echo "  [OK]       $label"
  else
    local pkg
    pkg="$(pkg_name "$logical")"
    echo "  [REQUIRED] $label${pkg:+  -> package: $pkg}"
    [ -n "$pkg" ] && REQ_PKGS+=("$pkg")
  fi
}

check_rec() {
  local label="$1" ok="$2" logical="$3" why="$4"
  if [ "$ok" = "1" ]; then
    echo "  [OK]       $label"
  else
    local pkg
    pkg="$(pkg_name "$logical")"
    echo "  [OPTIONAL] $label${pkg:+  -> package: $pkg}"
    echo "             $why"
    [ -n "$pkg" ] && REC_PKGS+=("$pkg")
  fi
}

command -v curl >/dev/null 2>&1 && check_req "curl" 1 curl || check_req "curl" 0 curl
command -v tar >/dev/null 2>&1 && check_req "tar archiver" 1 tar || check_req "tar archiver" 0 tar
command -v xz >/dev/null 2>&1 && check_req "XZ decompression (xz)" 1 xz || check_req "XZ decompression (xz)" 0 xz

echo ""
echo "Checking recommended components:"
has_appindicator && check_rec "System tray library" 1 appindicator "Shows the WinDM icon in your panel." || check_rec "System tray library" 0 appindicator "Shows the WinDM icon in your panel."
if [ "$SESSION" = "wayland" ]; then
  command -v wl-copy >/dev/null 2>&1 && check_rec "Wayland clipboard helper" 1 wl-clipboard "Enables copying downloaded files/GIFs." || check_rec "Wayland clipboard helper" 0 wl-clipboard "Enables copying downloaded files/GIFs."
else
  command -v xclip >/dev/null 2>&1 && check_rec "X11 clipboard helper" 1 xclip "Enables copying downloaded files/GIFs." || check_rec "X11 clipboard helper" 0 xclip "Enables copying downloaded files/GIFs."
fi
has_browser && check_rec "Chromium-based browser" 1 chromium "Used only for headless Page Capture & SVG Grabber." || check_rec "Chromium-based browser" 0 chromium "Used only for headless Page Capture & SVG Grabber."

echo ""
echo "Note: yt-dlp, Deno, and FFmpeg/ffprobe do NOT need to be installed manually."
echo "      WinDM downloads, verifies (SHA-256), and updates them in ~/.local/share/WinDM/tools/."
echo ""

if [ "$MODE" = "check" ]; then
  exit 0
fi

# ------------------------------------------------------------------ install deps
PREFIX="$(install_cmd_prefix)"
run_or_print() {
  if [ "$MODE" = "dry-run" ]; then
    echo "  [dry-run] $*"
  else
    eval "$*"
  fi
}

if [ "${#REQ_PKGS[@]}" -gt 0 ]; then
  if [ -z "$PREFIX" ]; then
    echo "Please install required packages manually: ${REQ_PKGS[*]}" >&2
    exit 1
  fi
  echo "Required packages to install: ${REQ_PKGS[*]}"
  echo "Command: $PREFIX ${REQ_PKGS[*]}"
  if [ "$MODE" = "dry-run" ] || confirm "Install required packages now?"; then
    run_or_print "$PREFIX ${REQ_PKGS[*]}"
  else
    echo "Cancelled before installing required packages."
    exit 1
  fi
  echo ""
fi

if [ "${#REC_PKGS[@]}" -gt 0 ] && [ -n "$PREFIX" ]; then
  echo "Recommended packages available: ${REC_PKGS[*]}"
  echo "Command: $PREFIX ${REC_PKGS[*]}"
  if [ "$MODE" = "dry-run" ] || confirm "Install recommended packages too?"; then
    run_or_print "$PREFIX ${REC_PKGS[*]}"
  else
    echo "Skipping recommended packages."
  fi
  echo ""
fi

# ------------------------------------------------------------------ install app
case "$FAMILY" in
  debian) PKG_EXT="deb" ;;
  fedora|suse) PKG_EXT="rpm" ;;
  *) PKG_EXT="AppImage" ;;
esac

if [ "$MODE" = "dry-run" ]; then
  echo "  [dry-run] Would fetch latest WinDM-Linux .$PKG_EXT from https://github.com/$REPO/releases"
  echo "  [dry-run] Would verify SHA256SUMS.txt and install it."
  exit 0
fi

if [ -n "$VERSION" ]; then
  RELEASE_API="https://api.github.com/repos/$REPO/releases/tags/$VERSION"
else
  RELEASE_API="https://api.github.com/repos/$REPO/releases/latest"
fi

echo "Checking latest WinDM-Linux release from github.com/$REPO..."
JSON="$(curl -fsSL "$RELEASE_API")" || {
  echo "No published release found at $RELEASE_API yet." >&2
  echo "Build from source or publish a tag release first (see docs/BUILDING.md)." >&2
  exit 1
}

ASSET_URL="$(printf '%s' "$JSON" | grep -oE "https://[^\"]+\.$PKG_EXT" | head -n 1 || true)"
SUMS_URL="$(printf '%s' "$JSON" | grep -oE "https://[^\"]+SHA256SUMS\.txt" | head -n 1 || true)"

if [ -z "$ASSET_URL" ]; then
  echo "Could not find a .$PKG_EXT asset in the release; falling back to .AppImage..."
  PKG_EXT="AppImage"
  ASSET_URL="$(printf '%s' "$JSON" | grep -oE "https://[^\"]+\.AppImage" | head -n 1 || true)"
fi
if [ -z "$ASSET_URL" ]; then
  echo "No downloadable Linux package found in release." >&2
  exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT
FILE_NAME="$(basename "$ASSET_URL")"
DEST="$TMP_DIR/$FILE_NAME"

echo "Downloading $FILE_NAME..."
curl -fSL "$ASSET_URL" -o "$DEST"

if [ -n "$SUMS_URL" ]; then
  curl -fsSL "$SUMS_URL" -o "$TMP_DIR/SHA256SUMS.txt"
  EXPECTED="$(grep -F "  $FILE_NAME" "$TMP_DIR/SHA256SUMS.txt" | awk '{print $1}' | head -n 1 || true)"
  if [ -n "$EXPECTED" ]; then
    ACTUAL="$(sha256sum "$DEST" | awk '{print $1}')"
    if [ "$ACTUAL" != "$EXPECTED" ]; then
      echo "SHA-256 verification failed for $FILE_NAME!" >&2
      exit 1
    fi
    echo "SHA-256 verified."
  fi
fi

case "$PKG_EXT" in
  deb)
    sudo apt-get install -y "$DEST"
    ;;
  rpm)
    if command -v dnf >/dev/null 2>&1; then
      sudo dnf install -y "$DEST"
    else
      sudo zypper --non-interactive install --allow-unsigned-rpm "$DEST"
    fi
    ;;
  AppImage)
    mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
    chmod +x "$DEST"
    APP_PATH="$HOME/.local/bin/WinDM.AppImage"
    mv "$DEST" "$APP_PATH"
    cat > "$HOME/.local/share/applications/windm.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=WinDM
Comment=Fast download manager for files, videos, music, and torrents
Exec="$APP_PATH"
Terminal=false
Categories=Network;FileTransfer;
EOF
    echo "Installed AppImage to $APP_PATH and created desktop entry."
    ;;
esac

echo ""
echo "WinDM-Linux is installed! Launch it from your application menu or run 'windm'."
echo "On first launch, WinDM's Setup Assistant can finish any optional checks automatically."
