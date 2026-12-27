Ginrose Studio 26.1.6.0 comes with ginrose-rosemary 26.1.6.0, on Rosemary 0.6.1.

- **Update button:** the launcher can update itself. **System** shows its version, and a notice at the start says when a new one is out. It works for installs in your home folder; a package or the Flatpak is updated as it was installed, and there the button opens the release page.
- **Web windows on GNOME:** Studio crashed as a web window opened, because GTK 3 was loaded next to GTK 4 ([#15](https://github.com/nunreasonable/ginrose/issues/15)). It is kept out now, also in the Flatpak.
- **Audio:** closing an audio stream no longer risks a freeze.
- **Controllers:** **System** names the connected game controllers, and they vibrate. Only virtual controllers have tested this so far.
- **ARM:** closing Studio no longer stops the work that makes its next start faster. This was not tested on a real ARM machine.
- **Since 26.1.4.0**, also from Ginrose: the launcher follows your desktop's light or dark preference, and full screen runs at full speed again.

Installs in your home folder need this version by hand once more; from here on the button does it.

Built from tag [studio-v26.1.6.0](https://github.com/nunreasonable/ginrose/tree/studio-v26.1.6.0) of nunreasonable/ginrose. Rosemary source: [nunreasonable/ginrose-rosemary@ginrose-26.1.6.0](https://github.com/nunreasonable/ginrose-rosemary/tree/ginrose-26.1.6.0) (tag `ginrose-26.1.6.0`).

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
sudo pacman -U ginrose-studio-bin-26.1.6.0-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.1.6.0_amd64.deb
sudo dnf install ./ginrose-studio-26.1.6.0-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_26.1.6.0_arm64.deb` or `ginrose-studio-26.1.6.0-1.aarch64.rpm` instead.
