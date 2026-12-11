#!/bin/sh
# Install Ginrose for the current user, without Flatpak.
#
#   ./install.sh              download the latest release (tags vAA.X.Y.Z;
#                             Ginrose Studio's are studio-vAA.X.Y.Z)
#   ./install.sh --source     build from this checkout instead (needs cargo)
#   ./install.sh --studio     Ginrose Studio instead of Ginrose (either way)
#
# Add --with-rosemary to also install ginrose-rosemary, Ginrose's fork of
# Rosemary with the fixes not in the official one yet, which needs SDL 3.4 and
# a recent distro. Without it, the setup offers that or the official AppImage.
#
# Nothing is written outside your home folder.
set -eu

REPO="nunreasonable/ginrose"
# Ginrose and Ginrose Studio are released from the same repository, each
# under its own tags.
TAG=v
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"

say() { printf '\033[1;35m::\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m!!\033[0m %s\n' "$*" >&2; exit 1; }

# Release files for FreeBSD end in -freebsd, OpenBSD's in -openbsd; Linux's
# have no suffix.
case "$(uname -s)" in
    Linux) os= libs="ldconfig -p" ;;
    FreeBSD) os=-freebsd libs="ldconfig -r" ;;
    OpenBSD) os=-openbsd libs="ldconfig -r" ;;
    *) die "Ginrose runs on Linux, FreeBSD and OpenBSD." ;;
esac
# The CPU as release files name it. The BSDs' are built for x86_64 only.
case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) die "Ginrose is built for x86_64 and aarch64." ;;
esac
[ -z "$os" ] || [ "$arch" = x86_64 ] || die "Ginrose is built for x86_64 on the BSDs."

missing=""
# The version after .so differs between systems (OpenBSD's has two numbers).
for lib in libgtk-4.so libadwaita-1.so; do
    $libs 2>/dev/null | grep -q "$lib" || missing="$missing $lib"
done
# FreeBSD's GTK package brings no font, and without one every label is blank.
if [ "$os" = -freebsd ] && [ -z "$(fc-list 2>/dev/null | head -n1)" ]; then
    missing="$missing a font"
fi
if [ -n "$missing" ]; then
    say "Missing:$missing"
    say "Fedora: sudo dnf install gtk4 libadwaita"
    say "Debian/Ubuntu: sudo apt install libgtk-4-1 libadwaita-1-0"
    say "Arch: sudo pacman -S gtk4 libadwaita"
    say "FreeBSD: sudo pkg install gtk4 libadwaita dejavu"
    say "OpenBSD: doas pkg_add gtk+4 libadwaita"
    die "Install those, then run this again."
fi

from_source=0
with_rosemary=0
name=ginrose
for arg in "$@"; do
    case "$arg" in
        --source) from_source=1 ;;
        --with-rosemary) with_rosemary=1 ;;
        --studio) name=ginrose-studio TAG=studio-v ;;
        *) die "Unknown option: $arg" ;;
    esac
done
[ "$os$with_rosemary" != -openbsd1 ] || die "Rosemary does not run on OpenBSD yet: leave out --with-rosemary."
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/$name"

mkdir -p "$BIN_DIR" "$DATA_DIR/rosemary"
# The newest file whose name matches $1 in a release of this kind. Releases
# come newest first, and each file's address holds its release's tag.
latest() {
    curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=50" \
        | grep -o "\"browser_download_url\": *\"[^\"]*/download/$TAG[0-9][^/\"]*/[^\"]*$1\"" \
        | head -n1 | sed 's/.*"\(https[^"]*\)"/\1/'
}

if [ "$from_source" = 1 ]; then
    command -v cargo >/dev/null || die "--source needs Rust (https://rustup.rs)."
    cd "$(dirname "$0")"
    say "Building $name"
    cargo build --release
    install -m755 "target/release/$name" "$BIN_DIR/$name"
else
    command -v curl >/dev/null || die "curl is needed to download Ginrose."
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    say "Finding the latest release"
    # A digit after the name, so Ginrose's never matches Ginrose Studio's.
    url=$(latest "$name-[0-9][^\"]*$arch$os\\.tar\\.gz")
    [ -n "$url" ] || die "No $name release found for $REPO."
    say "Downloading $(basename "$url")"
    curl -fL --progress-bar "$url" -o "$tmp/$name.tar.gz"
    tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
    # At the top of the archive, or in a folder named after the release.
    binary=$(find "$tmp" -type f -name "$name" | head -n1)
    [ -n "$binary" ] || die "The archive has no $name in it."
    install -m755 "$binary" "$BIN_DIR/$name"
fi

if [ "$with_rosemary" = 1 ]; then
    command -v curl >/dev/null || die "curl is needed to download Rosemary."
    url=$(latest "rosemary-ginrose-$arch$os")
    [ -n "$url" ] || die "No Rosemary build in the latest $name release."
    say "Downloading ginrose-rosemary"
    curl -fL --progress-bar "$url" -o "$DATA_DIR/rosemary/rosemary.new"
    chmod 755 "$DATA_DIR/rosemary/rosemary.new"
    mv -f "$DATA_DIR/rosemary/rosemary.new" "$DATA_DIR/rosemary/rosemary"
    # The launcher then offers each new ginrose-rosemary release.
    printf ginrose-rosemary > "$DATA_DIR/rosemary/source"
fi

"$BIN_DIR/$name" install-desktop
say "$name is installed in $BIN_DIR"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) say "Add $BIN_DIR to your PATH to run $name from a terminal." ;;
esac

if [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then
    say "Opening the setup"
    nohup "$BIN_DIR/$name" setup >/dev/null 2>&1 &
else
    say "Run '$name setup' from your desktop to finish."
fi
