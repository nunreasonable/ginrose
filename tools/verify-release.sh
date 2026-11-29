#!/bin/sh
# Check that an official release was built from this source: rebuild the
# tagged commit and compare its binaries with the ones released. Ginrose and
# Ginrose Studio are released separately, so each is checked when its
# repository has a release of this version.
#
#   tools/verify-release.sh 0.2.6
#
# Needs git, curl, sha256sum and Rust (rust-toolchain.toml picks the version).
set -eu
version=${1:?usage: tools/verify-release.sh VERSION}
cd "$(dirname "$0")/.."
release="https://github.com/nunreasonable/ginrose-installer/releases/download/v$version"
tmp=$(mktemp -d)
trap 'git worktree remove --force "$tmp/src" 2>/dev/null; rm -rf "$tmp"' EXIT INT TERM

git rev-parse -q --verify "refs/tags/v$version" >/dev/null \
    || git fetch -q origin "refs/tags/v$version:refs/tags/v$version"
git worktree add -q --detach "$tmp/src" "v$version"

player="ginrose-$version-x86_64.tar.gz"
mkdir "$tmp/player"
if curl -fsSL -o "$tmp/player/SHA256SUMS" "$release/SHA256SUMS" 2>/dev/null \
    && grep -q " $player\$" "$tmp/player/SHA256SUMS"; then
    echo ":: Downloading the Ginrose release"
    curl -fsSL -o "$tmp/player/$player" "$release/$player"
    (cd "$tmp/player" && grep " $player\$" SHA256SUMS | sha256sum -c --quiet -)
    tar -xzf "$tmp/player/$player" -C "$tmp"
fi

echo ":: Building v$version"
(
    cd "$tmp/src"
    export SOURCE_DATE_EPOCH="$(git log -1 --format=%ct)"
    export RUSTFLAGS="--remap-path-prefix=$PWD=/ginrose --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
    cargo build --release --locked --quiet
)

compare() {
    official=$(sha256sum < "$1" | cut -d' ' -f1)
    rebuilt=$(sha256sum < "$2" | cut -d' ' -f1)
    echo "$3 official: $official"
    echo "$3 rebuilt:  $rebuilt"
    [ "$official" = "$rebuilt" ]
}
same=1
checked=0
if [ -f "$tmp/ginrose-$version/ginrose" ]; then
    compare "$tmp/ginrose-$version/ginrose" "$tmp/src/target/release/ginrose" ginrose || same=0
    checked=1
fi
# Ginrose Studio's builds are released from their own repository.
studio="ginrose-studio-$version-x86_64.tar.gz"
studio_release="https://github.com/nunreasonable/ginrose-studio/releases/download/v$version"
mkdir "$tmp/studio"
if curl -fsSL -o "$tmp/studio/SHA256SUMS" "$studio_release/SHA256SUMS" 2>/dev/null \
    && grep -q " $studio\$" "$tmp/studio/SHA256SUMS"; then
    echo ":: Downloading the Ginrose Studio release"
    curl -fsSL -o "$tmp/studio/$studio" "$studio_release/$studio"
    (cd "$tmp/studio" && grep " $studio\$" SHA256SUMS | sha256sum -c --quiet -)
    mv "$tmp/studio/$studio" "$tmp/$studio"
    tar -xzf "$tmp/$studio" -C "$tmp"
    compare "$tmp/ginrose-studio-$version/ginrose-studio" \
        "$tmp/src/target/release/ginrose-studio" ginrose-studio || same=0
    checked=1
fi
if [ "$checked" = 0 ]; then
    echo "!! Neither ginrose-installer nor ginrose-studio has a release v$version." >&2
    exit 1
fi
if [ "$same" = 1 ]; then
    echo ":: The release matches its source."
else
    echo "!! They differ: the release was not built from this tag, or the build is not reproducible here." >&2
    exit 1
fi
