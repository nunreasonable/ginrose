#!/bin/sh
# Install the Flatpak of Ginrose, or of Ginrose Studio, for the current user.
#
#   curl -fsSL https://raw.githubusercontent.com/nunreasonable/ginrose/main/install-flatpak.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/nunreasonable/ginrose/main/install-flatpak.sh | sh -s -- --studio
#
# Downloads the latest release's bundle, checks it against SHA256SUMS, installs
# the GNOME runtime it needs from Flathub, then installs the app itself.
# Everything goes into your user's Flatpak installation; nothing needs root.
set -eu

REPO="nunreasonable/ginrose"
RUNTIME="org.gnome.Platform//51"
# Ginrose and Ginrose Studio are released from the same repository, each under
# its own tags.
TAG=v
NAME="Ginrose"
APP="me.daeese.apps.ginrose"
CLIENT=player
SCHEMES="roblox roblox-player"
for arg in "$@"; do
    case "$arg" in
        --studio)
            TAG=studio-v
            NAME="Ginrose Studio"
            APP="me.daeese.apps.ginrose.studio"
            CLIENT=editor
            SCHEMES="roblox-studio roblox-studio-auth"
            ;;
        *) printf 'Unknown option: %s\n' "$arg" >&2; exit 1 ;;
    esac
done
# The aarch64 bundle carries the CPU in its name, the x86_64 one does not.
case "$(uname -m)" in
    x86_64) BUNDLE="$APP.flatpak" ;;
    aarch64) BUNDLE="$APP.aarch64.flatpak" ;;
    *) BUNDLE= ;;
esac

say() { printf '\033[1;35m::\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m!!\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(uname -s)" = Linux ] || die "$NAME runs on Linux."
[ -n "$BUNDLE" ] || die "$NAME is built for x86_64 and aarch64."
command -v flatpak >/dev/null || die "Install Flatpak first: https://flatpak.org/setup/"
command -v curl >/dev/null || die "curl is needed to download $NAME."
command -v sha256sum >/dev/null || die "sha256sum is needed to check the download."

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

say "Finding the latest release"
# Releases come newest first, and each file's address holds its release's tag.
url=$(curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=50" \
    | grep -o "\"browser_download_url\": *\"[^\"]*/download/$TAG[0-9][^/\"]*/$BUNDLE\"" \
    | head -n1 | sed 's/.*"\(https[^"]*\)"/\1/')
[ -n "$url" ] || die "No $NAME release found."
base=${url%/*}

say "Downloading $NAME $(basename "$base" | sed "s/^$TAG//")"
curl -fL --progress-bar -o "$tmp/$BUNDLE" "$url" \
    || die "Could not download $BUNDLE."
curl -fsSL -o "$tmp/SHA256SUMS" "$base/SHA256SUMS" \
    || die "Could not download SHA256SUMS."
(cd "$tmp" && grep " $BUNDLE\$" SHA256SUMS | sha256sum -c --quiet -) \
    || die "The download does not match SHA256SUMS; not installing it."

say "Adding Flathub for the runtime"
flatpak remote-add --user --if-not-exists flathub \
    https://dl.flathub.org/repo/flathub.flatpakrepo

say "Installing $RUNTIME"
flatpak install --user -y --noninteractive flathub "$RUNTIME"

say "Installing $NAME"
flatpak install --user -y --noninteractive --reinstall "$tmp/$BUNDLE"

# Roblox's links: the Play buttons for Ginrose, "Edit in Studio" and the
# browser login for Ginrose Studio. A handler the user already chose is kept.
if command -v xdg-mime >/dev/null; then
    for scheme in $SCHEMES; do
        handler=$(xdg-mime query default "x-scheme-handler/$scheme" || true)
        if [ -z "$handler" ]; then
            xdg-mime default "$APP.$CLIENT.desktop" "x-scheme-handler/$scheme" || true
        fi
    done
fi

say "Done. Open $NAME from your app menu, or run: flatpak run $APP"
