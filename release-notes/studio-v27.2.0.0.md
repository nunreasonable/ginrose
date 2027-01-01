Ginrose Studio 27.2.0.0 comes with ginrose-rosemary 27.2.0.0, on Rosemary 0.6.1.

- **Memory:** in long sessions, memory could climb by gigabytes. Each upload to the GPU left about 20 KB behind; it now leaves about 4. Measured in Ginrose, not in Studio.
- **Closing:** the launcher no longer crashes as its window closes on desktops that take an icon from each window. On those, it also crashed at the end of the first setup. The cause is in GTK 4.22. Closing it right after opening a list could also crash it, on NVIDIA cards.
- **Settings:** some have clearer names and explanations. Ginrose's new window is not in Studio yet.

Built from tag [studio-v27.2.0.0](https://github.com/nunreasonable/ginrose/tree/studio-v27.2.0.0) of nunreasonable/ginrose. Rosemary source: [nunreasonable/ginrose-rosemary@ginrose-27.2.0.0](https://github.com/nunreasonable/ginrose-rosemary/tree/ginrose-27.2.0.0) (tag `ginrose-27.2.0.0`).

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
sudo pacman -U ginrose-studio-bin-27.2.0.0-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_27.2.0.0_amd64.deb
sudo dnf install ./ginrose-studio-27.2.0.0-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_27.2.0.0_arm64.deb` or `ginrose-studio-27.2.0.0-1.aarch64.rpm` instead.
