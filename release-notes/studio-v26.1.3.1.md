Ginrose Studio 26.1.3.1 no longer crashes on GNOME as a web window opens, and can uninstall itself.

- **ginrose-rosemary 26.1.3.1:** libdecor stays off from the moment SDL starts its video. On GNOME, libdecor's GTK plugin loaded GTK 3 next to the GTK 4 of Studio's web windows, and Studio crashed as one opened, for example when a place loaded ([#15](https://github.com/nunreasonable/ginrose/issues/15)).
- **Uninstall:** on the **Studio** tab, under the folder buttons, **Uninstall** closes Roblox Studio and deletes it, the prefix with every file in it (your local plugins too), the settings, the logs and the menu entries. A Ginrose Studio installed in your home folder is removed too. For a package or the Flatpak, it then shows the command that removes the program.
- **Readable on any desktop:** the text stays light on Studio's dark backgrounds when the desktop prefers light or says nothing, as a bare window manager does.

Built from tag [studio-v26.1.3.1](https://github.com/nunreasonable/ginrose/tree/studio-v26.1.3.1) of nunreasonable/ginrose. Rosemary source: [nunreasonable/ginrose-rosemary@ginrose-26.1.3.1](https://github.com/nunreasonable/ginrose-rosemary/tree/ginrose-26.1.3.1) (tag `ginrose-26.1.3.1`).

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
sudo pacman -U ginrose-studio-bin-26.1.3.1-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.1.3.1_amd64.deb
sudo dnf install ./ginrose-studio-26.1.3.1-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_26.1.3.1_arm64.deb` or `ginrose-studio-26.1.3.1-1.aarch64.rpm` instead.
