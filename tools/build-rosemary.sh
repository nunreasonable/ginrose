#!/bin/sh
# Build Ginrose's Rosemary as it is released, rosemary-ginrose-<arch> for this
# machine's CPU: for any x86-64-v2 one, or any aarch64 one, needing glibc 2.39
# or newer. Run it as root in a debian:trixie container, from a checkout of
# this repository:
#
#   tools/build-rosemary.sh path/to/rosemary/checkout out-dir
#
# Debian's libcurl has versioned symbols (CURL_OPENSSL_4) that other
# distributions' libcurl does not, so Rosemary is linked against a stub with
# libcurl's soname and the symbols it uses, unversioned; the system's real
# libcurl is the one loaded when it runs.
set -eu
usage="usage: tools/build-rosemary.sh path/to/rosemary out-dir"
src=$(cd "${1:?$usage}" && pwd)
mkdir -p "${2:?$usage}"
out=$(cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
arch=$(uname -m)

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends build-essential pkg-config \
    libcurl4-openssl-dev zlib1g-dev libsdl3-dev libxkbcommon-dev curl \
    ca-certificates git cmake clang >/dev/null
command -v cargo >/dev/null || {
    curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain 1.99 >/dev/null
    . "$HOME/.cargo/env"
}

# Rosemary's OpenAL is built against SDL 3.4's headers, and Debian has 3.2.
# It takes only the headers: SDL itself is loaded when Rosemary runs.
sdl=3.4.20
sdl_sum=f3bb06f55bed9557227a700af2ea62e49497ebdf58037732a731a5fb3ef8581f
headers=$(mktemp -d)
curl -fsSL -o "$headers/sdl.tar.gz" \
    "https://github.com/libsdl-org/SDL/releases/download/release-$sdl/SDL3-$sdl.tar.gz"
echo "$sdl_sum  $headers/sdl.tar.gz" | sha256sum -c - >/dev/null
tar xzf "$headers/sdl.tar.gz" -C "$headers" "SDL3-$sdl/include"
printf 'Name: sdl3\nDescription: SDL3 headers\nVersion: %s\nCflags: -I%s\nLibs: -lSDL3\n' \
    "$sdl" "$headers/SDL3-$sdl/include" > "$headers/sdl3.pc"
export PKG_CONFIG_PATH="$headers"

shim=$(mktemp -d)
sed 's/.*/void &(void) {}/' "$here/rosemary-curl-symbols.txt" > "$shim/curl.c"
cc -shared -fPIC -Wl,-soname,libcurl.so.4 -o "$shim/libcurl.so" "$shim/curl.c"
# pkg-config hands the linker the system's library folder before LIBRARY_PATH,
# so the system's link to libcurl is the one that must lead to the stub.
ln -sf "$shim/libcurl.so" "/usr/lib/$arch-linux-gnu/libcurl.so"

cd "$src"
cpu=
[ "$arch" = x86_64 ] && cpu="-C target-cpu=x86-64-v2"
# On aarch64, GCC refuses the target("neon") attribute that MojoAL takes from
# SDL's headers, and clang takes it.
[ "$arch" = aarch64 ] && export CC=clang CXX=clang++
RUSTFLAGS="$cpu" CARGO_TARGET_DIR="$out/target" LIBRARY_PATH="$shim" \
    cargo +1.99 build --locked --bin rosemary --profile fullnative
binary="$out/rosemary-ginrose-$arch"
install -m755 "$out/target/fullnative/rosemary" "$binary"

glibc=$(objdump -T "$binary" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n1)
echo "needs $glibc"
[ "$(printf '%s\nGLIBC_2.39\n' "$glibc" | sort -V | tail -n1)" = GLIBC_2.39 ] \
    || { echo "!! $binary needs $glibc, newer than 2.39" >&2; exit 1; }
if objdump -T "$binary" | grep -q CURL_OPENSSL; then
    echo "!! $binary needs Debian's versioned libcurl symbols" >&2
    exit 1
fi
