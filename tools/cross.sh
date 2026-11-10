#!/bin/sh
# Build ginrose and ginrose-studio for another CPU, in a Debian 13 container,
# for tools/flatpak.sh to package:
#
#   tools/cross.sh [aarch64]
#
# The binaries land in target/<arch>-unknown-linux-gnu/release/ and, like the
# x86_64 ones, need glibc 2.39, GTK 4.14 and libadwaita 1.6, which Debian 13
# has. Needs podman; the toolchain is rust-toolchain.toml's.
set -eu
cd "$(dirname "$0")/.."
arch=${1:-aarch64}
case "$arch" in
    aarch64) debian=arm64 ;;
    *) echo "tools/cross.sh: no cross build for $arch" >&2; exit 1 ;;
esac
triple=$arch-unknown-linux-gnu
toolchain=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
epoch=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}
# Cargo's downloads and the container's toolchain are kept between runs. The
# source and Cargo's home sit at /ginrose and /cargo, the paths the x86_64
# build remaps its own to.
mkdir -p target/cross-cache/cargo target/cross-cache/rustup
podman run --rm --security-opt label=disable \
    -v "$PWD:/ginrose" -w /ginrose \
    -v "$PWD/target/cross-cache/cargo:/cargo" \
    -v "$PWD/target/cross-cache/rustup:/rustup" \
    -e CARGO_HOME=/cargo -e RUSTUP_HOME=/rustup \
    -e SOURCE_DATE_EPOCH="$epoch" \
    docker.io/library/debian:trixie sh -euc "
export DEBIAN_FRONTEND=noninteractive
dpkg --add-architecture $debian
apt-get update -qq
apt-get install -y -qq --no-install-recommends curl ca-certificates pkg-config gcc libc6-dev \
    gcc-$arch-linux-gnu libc6-dev-$debian-cross \
    libgtk-4-dev:$debian libadwaita-1-dev:$debian >/dev/null
[ -x /cargo/bin/rustup ] || curl -sSf https://sh.rustup.rs |
    sh -s -- -y -q --profile minimal --default-toolchain none --no-modify-path >/dev/null
export PATH=/cargo/bin:\$PATH
rustup toolchain install --profile minimal $toolchain --target $triple >/dev/null
export CARGO_TARGET_$(echo "$triple" | tr a-z- A-Z_)_LINKER=$arch-linux-gnu-gcc
export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_LIBDIR=/usr/lib/$arch-linux-gnu/pkgconfig:/usr/share/pkgconfig
cargo build --release --locked --target $triple
"
ls -l "target/$triple/release/ginrose" "target/$triple/release/ginrose-studio"
