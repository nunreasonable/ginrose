Ginrose Studio 26.1.3.0 gets the performance panel of Ginrose 26.1.3.0 and its ginrose-rosemary.

- **Performance panel:** in **Graphics**, **Performance panel** shows the frame rate, frame times, Roblox Studio's CPU and memory, and the GPU's load, memory and temperature over the window, with the last 30 seconds of frame rate. **Shift + F12** hides or shows it.
- **ginrose-rosemary 26.1.3.0:** up to date with upstream Rosemary, with text back on AMD GPUs under FreeBSD and input read all at once each frame.

Built from tag [studio-v26.1.3.0](https://github.com/nunreasonable/ginrose/tree/studio-v26.1.3.0) of nunreasonable/ginrose. Rosemary source: [nunreasonable/ginrose-rosemary@ginrose-26.1.3.0](https://github.com/nunreasonable/ginrose-rosemary/tree/ginrose-26.1.3.0) (tag `ginrose-26.1.3.0`).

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
sudo pacman -U ginrose-studio-bin-26.1.3.0-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.1.3.0_amd64.deb
sudo dnf install ./ginrose-studio-26.1.3.0-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_26.1.3.0_arm64.deb` or `ginrose-studio-26.1.3.0-1.aarch64.rpm` instead.
