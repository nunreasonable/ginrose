#!/bin/sh
# Check that an official release was built from this source: rebuild its tag
# and compare the binary with the one released.
#
#   tools/verify-release.sh v26.0.5.1          Ginrose
#   tools/verify-release.sh studio-v26.0.6.0   Ginrose Studio
#
# Needs git, curl, sha256sum and Rust (rust-toolchain.toml picks the version).
set -eu
usage="usage: tools/verify-release.sh vAA.X.Y.Z | studio-vAA.X.Y.Z"
tag=${1:?$usage}
case "$tag" in
    studio-v[0-9]*) name=ginrose-studio version=${tag#studio-v} ;;
    v[0-9]*) name=ginrose version=${tag#v} ;;
    *) echo "$usage" >&2; exit 2 ;;
esac
cd "$(dirname "$0")/.."
release="https://github.com/nunreasonable/ginrose/releases/download/$tag"
archive="$name-$version-x86_64.tar.gz"
tmp=$(mktemp -d)
trap 'git worktree remove --force "$tmp/src" 2>/dev/null; rm -rf "$tmp"' EXIT INT TERM

git rev-parse -q --verify "refs/tags/$tag" >/dev/null \
    || git fetch -q origin "refs/tags/$tag:refs/tags/$tag"
git worktree add -q --detach "$tmp/src" "$tag"

echo ":: Downloading $tag"
curl -fsSL -o "$tmp/$archive" "$release/$archive"
curl -fsSL -o "$tmp/SHA256SUMS" "$release/SHA256SUMS"
(cd "$tmp" && grep " $archive\$" SHA256SUMS | sha256sum -c --quiet -)
tar -xzf "$tmp/$archive" -C "$tmp"

echo ":: Building $tag"
(
    cd "$tmp/src"
    export SOURCE_DATE_EPOCH="$(git log -1 --format=%ct)"
    export RUSTFLAGS="--remap-path-prefix=$PWD=/ginrose --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
    cargo build --release --locked --quiet
)

official=$(sha256sum < "$tmp/$name-$version/$name" | cut -d' ' -f1)
rebuilt=$(sha256sum < "$tmp/src/target/release/$name" | cut -d' ' -f1)
echo "$name official: $official"
echo "$name rebuilt:  $rebuilt"
if [ "$official" = "$rebuilt" ]; then
    echo ":: The release matches its source."
else
    echo "!! They differ: the release was not built from this tag, or the build is not reproducible here." >&2
    exit 1
fi
