Ginrose Studio 26.1.4.0 comes with ginrose-rosemary 26.1.4.0, on Rosemary 0.6.0.

- **Rosemary 0.6.0**, with work from QuadraHQ/rosemary-fork: floating panels you drag out of Studio dock again on Wayland, and `ROSEMARY_HUGE_PAGES=0` turns huge pages off, which takes Studio from about 2 GB of memory to 1.7 GB.
- **No crash where GTK 3 is loaded:** on some GNOME setups, something still loads GTK 3 next to the GTK 4 of Studio's web windows, and Studio crashed as one opened ([#15](https://github.com/nunreasonable/ginrose/issues/15)). Now the web window does not open instead, and the log lists the loaded libraries, to find what brought GTK 3 in.
- **License:** Ginrose Studio stays GPL-3.0-or-later. Its additional terms, the rules for the name and logo, and the credits are now in [EULA.md](https://github.com/nunreasonable/ginrose/blob/studio-v26.1.4.0/EULA.md) and [CREDITS.md](https://github.com/nunreasonable/ginrose/blob/studio-v26.1.4.0/CREDITS.md). Earlier versions keep the license they were released with.

Built from tag [studio-v26.1.4.0](https://github.com/nunreasonable/ginrose/tree/studio-v26.1.4.0) of nunreasonable/ginrose. Rosemary source: [nunreasonable/ginrose-rosemary@ginrose-26.1.4.0](https://github.com/nunreasonable/ginrose-rosemary/tree/ginrose-26.1.4.0) (tag `ginrose-26.1.4.0`).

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
sudo pacman -U ginrose-studio-bin-26.1.4.0-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.1.4.0_amd64.deb
sudo dnf install ./ginrose-studio-26.1.4.0-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_26.1.4.0_arm64.deb` or `ginrose-studio-26.1.4.0-1.aarch64.rpm` instead.
