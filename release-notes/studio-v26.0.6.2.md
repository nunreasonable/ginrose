Ginrose Studio's dialogs stay floating on tiling desktops, Ginrose Studio is built for aarch64 (ARM64), and Rosemary moves to newer upstream work.

- **Dialogs:** a dialog such as "Save changes" or "Save Experience" is a floating window owned by Studio's main window, also when it is shown again. Closing it no longer leaves an empty bar behind, and a window can no longer become the owner of its own owner, which made SDL loop without end.
- **aarch64 (ARM64):** this release has aarch64 files too: the tarball, the Flatpak (`.aarch64.flatpak`), the Debian and RPM packages and Ginrose's Rosemary. On ARM, Ginrose Studio downloads Roblox's arm64 Studio. They are built on GitHub's ARM machines and have not been tried on ARM hardware yet. Arch Linux has no aarch64 build.
- **Rosemary** is the same as in Ginrose 26.0.7.0: upstream main ([microlift/rosemary@0f83d664](https://github.com/microlift/rosemary/commit/0f83d664)) plus Ginrose's open pull requests. New upstream work includes windows built from nibs (table, outline, stack, split and collection views), OpenAL through SDL3, Quartz event sources and fixes for emulated mode. Rosemary also does less work for each frame, from [QuadraHQ/rosemary-fork](https://github.com/QuadraHQ/rosemary-fork) by aubree.

Ginrose itself moves to 26.0.7.0.

Built from tag [studio-v26.0.6.2](https://github.com/nunreasonable/ginrose/tree/studio-v26.0.6.2) of nunreasonable/ginrose. Rosemary source: [nunreasonable/rosemary@ginrose-26.0.7.0](https://github.com/nunreasonable/rosemary/tree/18586f03760e0fa0d5b5729cd8e5c5b10220f3aa) (tag `ginrose-26.0.7.0`).

Install or update the Flatpak with:

```sh
curl -fsSL https://raw.githubusercontent.com/nunreasonable/ginrose/main/install-flatpak.sh | sh -s -- --studio
```

On FreeBSD:

```sh
sudo pkg install gtk4 libadwaita sdl3 curl mesa-libs dejavu webkit2-gtk_60 glib-networking
fetch -o - https://raw.githubusercontent.com/nunreasonable/ginrose/main/install.sh | sh -s -- --studio --with-rosemary
```

Or a package, from this release's files:

```sh
sudo pacman -U ginrose-studio-bin-26.0.6.2-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.0.6.2_amd64.deb
sudo dnf install ./ginrose-studio-26.0.6.2-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_26.0.6.2_arm64.deb` or `ginrose-studio-26.0.6.2-1.aarch64.rpm` instead.
