Ginrose Studio can choose the GPU that runs Studio, and moves to ginrose-rosemary, Ginrose's own Rosemary with newer upstream work.

- **GPU choice:** the **NVIDIA only** row is now a **GPU** list: **Automatic** or one of the machine's cards. Ginrose Studio tells Rosemary which card to use and gives Vulkan only that card's driver. An old **NVIDIA only** setting becomes the choice of the NVIDIA card.
- **Rosemary** is the same as in Ginrose 26.1.0.0: upstream main plus Ginrose's fixes. These include a Mach suspension handler on the normal stack, a double free in Foundation, receive rights that keep their name when a send fails, EVFILT_USER events that stay ready until they are cleared, a video memory answer for GPUs without their own memory, WebKit pages through OpenGL and `ROSEMARY_METAL_DEVICE` to choose the GPU.
- **Diagnostic:** `ginrose-studio status` prints the same report as Ginrose, with Studio's prefix and plugins. Your home folder shows as `~` and your user name as `<user>`.

Ginrose itself moves to 26.1.0.0.

Built from tag [studio-v26.1.0.0](https://github.com/nunreasonable/ginrose/tree/studio-v26.1.0.0) of nunreasonable/ginrose. Rosemary source: [nunreasonable/ginrose-rosemary@ginrose-26.1.0.0](https://github.com/nunreasonable/ginrose-rosemary/tree/ginrose-26.1.0.0) (tag `ginrose-26.1.0.0`).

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
sudo pacman -U ginrose-studio-bin-26.1.0.0-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.1.0.0_amd64.deb
sudo dnf install ./ginrose-studio-26.1.0.0-1.x86_64.rpm
```

On aarch64, take `ginrose-studio_26.1.0.0_arm64.deb` or `ginrose-studio-26.1.0.0-1.aarch64.rpm` instead.
