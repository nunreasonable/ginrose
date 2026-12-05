#!/bin/sh
# Build the release files into dist/:
#   ginrose-<version>-x86_64.tar.gz   the launcher, its installer and README
#   rosemary-ginrose-x86_64           Rosemary from the fork, when given its checkout
#
# With --studio, ginrose-studio-<version>-x86_64.tar.gz instead of the first.
# On FreeBSD the names end in -freebsd. Build there on the oldest FreeBSD
# release still supported: binaries run on that release and later ones only.
# On OpenBSD they end in -openbsd, and only run on the release they were built
# on. Rosemary there runs x86-64 code emulated only, so it is slow.
#
#   tools/package.sh [--studio] [path/to/rosemary/checkout]
#
# Rosemary is built for any x86-64-v2 CPU (2009 onwards) rather than this one,
# with the fork's link-time optimised profile.
set -eu
cd "$(dirname "$0")/.."
# AA.X.Y.Z: the year, then major, features and fixes. Cargo.toml holds AA.X.Y.
version=$(cat VERSION)
name=ginrose
if [ "${1:-}" = --studio ]; then
    name=ginrose-studio
    shift
fi
cargo build --release
# The packaged Rust on OpenBSD can be older than the fork asks for; it
# builds there with Rust 1.97 and later.
older=
case "$(uname -s)" in
    FreeBSD) os=-freebsd ;;
    OpenBSD) os=-openbsd older=--ignore-rust-version ;;
    *) os= ;;
esac
out="dist/$name-$version-x86_64$os"
rm -rf "$out" && mkdir -p "$out"
install -m755 "target/release/$name" "$out/$name"
cp install.sh README.md LICENSE "$out/"
tar -czf "$out.tar.gz" -C "$out" .
files="$out.tar.gz"
if [ -n "${1:-}" ]; then
    (cd "$1" && RUSTFLAGS="-C target-cpu=x86-64-v2" cargo build --bin rosemary --profile fullnative $older)
    install -m755 "$1/target/fullnative/rosemary" "dist/rosemary-ginrose-x86_64$os"
    files="$files dist/rosemary-ginrose-x86_64$os"
fi
# The other system's files stay listed, so the Linux and FreeBSD builds can
# share one SHA256SUMS: copy the one already made into dist/ first.
names=$(for f in $files; do basename "$f"; done)
(
    cd dist
    touch SHA256SUMS
    for n in $names; do grep -v "  $n\$" SHA256SUMS > SHA256SUMS.new || true; mv SHA256SUMS.new SHA256SUMS; done
    # OpenBSD has sha256, whose -r lines have one space where sha256sum's have
    # two.
    if command -v sha256sum >/dev/null; then
        sha256sum $names
    else
        sha256 -r $names | sed 's/ /  /'
    fi >> SHA256SUMS
)
echo "$files dist/SHA256SUMS"
