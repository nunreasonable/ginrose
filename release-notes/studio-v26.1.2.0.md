Ginrose Studio gets ginrose-rosemary from its own releases, with a version picker, plus the Rosemary and switches of Ginrose 26.1.1.1.

- **Version picker:** in **System**, with ginrose-rosemary as the source, **Version** lists its [releases](https://github.com/nunreasonable/ginrose-rosemary/releases). **Newest** follows each new one; a version picked stays until you change it. Press **Download** to get it. A Rosemary fix now comes out without a new Studio.
- **Update offer:** with **Newest**, Studio says when a new ginrose-rosemary is out as it opens, and **Update** gets it.
- **New switches:** **More stack for web windows**, in **System**, for a web window such as a sign-in page that crashes as it opens, and **Fewer retains on the Metal thread**, in **Graphics**, an experiment.
- **Translate Metal on its own thread** is faster with this Rosemary. Compare before keeping it.
- **NixOS:** the Nix package runs the Rosemary it builds, and a Rosemary that cannot start says so.
- **Rosemary** is the same as in Ginrose 26.1.1.1 and 26.1.2.0: a faster Metal thread, and the hand a program puts up over a button no longer flickers back to the arrow as the mouse moves.

Ginrose itself is at 26.1.2.0.

Built from tag [studio-v26.1.2.0](https://github.com/nunreasonable/ginrose/tree/studio-v26.1.2.0) of nunreasonable/ginrose. Rosemary source: [nunreasonable/ginrose-rosemary@ginrose-26.1.2.0](https://github.com/nunreasonable/ginrose-rosemary/tree/ginrose-26.1.2.0) (tag `ginrose-26.1.2.0`).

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
sudo pacman -U ginrose-studio-bin-26.1.2.0-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.1.2.0_amd64.deb
sudo dnf install ./ginrose-studio-26.1.2.0-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_26.1.2.0_arm64.deb` or `ginrose-studio-26.1.2.0-1.aarch64.rpm` instead.
