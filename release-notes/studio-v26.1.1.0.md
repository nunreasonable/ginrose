Ginrose Studio gets tabs, Ginrose's look, a launch wrapper and the new ginrose-rosemary.

- **Tabs:** **Studio**, **Graphics**, **Advanced** and **System**. **Graphics** and **System** are the same as in Ginrose, so Studio has Frame pacing, the Performance group and Rosemary upkeep, and the Rosemary source can be the **ginrose-rosemary dev** build.
- **New look:** a rose briar drawing behind the main page, and dark colors with an azure accent in every tab and in the title bar.
- **Launch wrapper:** a command to start Rosemary through, such as `gamescope -f --` or `prime-run`.
- **New switches:** **Keep the game on the performance cores**, **Faster shader math** and **Symbol keys follow the keyboard layout**, as in Ginrose.
- **Rosemary** is the same as in Ginrose 26.1.1.0: upstream's newest work, frames presented one display refresh apart, keys that are no longer lost between frames, merged mouse moves and cheaper sends, reference counts and composition.

Ginrose itself moves to 26.1.1.0.

Built from tag [studio-v26.1.1.0](https://github.com/nunreasonable/ginrose/tree/studio-v26.1.1.0) of nunreasonable/ginrose. Rosemary source: [nunreasonable/ginrose-rosemary@ginrose-26.1.1.0](https://github.com/nunreasonable/ginrose-rosemary/tree/ginrose-26.1.1.0) (tag `ginrose-26.1.1.0`).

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
sudo pacman -U ginrose-studio-bin-26.1.1.0-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.1.1.0_amd64.deb
sudo dnf install ./ginrose-studio-26.1.1.0-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_26.1.1.0_arm64.deb` or `ginrose-studio-26.1.1.0-1.aarch64.rpm` instead.
