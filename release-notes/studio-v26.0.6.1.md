Ginrose Studio now runs on FreeBSD, and no longer draws through OpenGL on the CPU when NVIDIA's driver is installed with no NVIDIA GPU.

- **FreeBSD:** this release has FreeBSD builds of Ginrose Studio and of Ginrose's Rosemary, the files whose names end in `-freebsd`, as Ginrose's releases do. Studio signs in and opens places. Its start page and login need WebKitGTK 6, which Rosemary loads; the install line below has it. It was tested on FreeBSD 15.1 in a virtual machine without a GPU, where everything is drawn by the CPU and is very slow, in sway: niri 26.04 crashed there.
- **"NVIDIA only"** limited Vulkan to NVIDIA's driver whenever that driver was installed, even with no NVIDIA GPU, as on a machine whose GPU is handed to a virtual machine. Vulkan was then left with no driver, and Studio fell back to OpenGL and drew garbage where its window was not painted. It now limits Vulkan only when there is an NVIDIA GPU.
- **On FreeBSD**, when a release has no Rosemary for it, the setup now says a FreeBSD build is what is missing.
- **Rosemary** is the same as in 26.0.6.0.

Ginrose itself stays on 26.0.6.0.

Built from tag [studio-v26.0.6.1](https://github.com/nunreasonable/ginrose/tree/studio-v26.0.6.1) of nunreasonable/ginrose. Rosemary source: [nunreasonable/rosemary@ginrose-26.0.6.0](https://github.com/nunreasonable/rosemary/tree/3d548fcc3c10f8d7d00c59276c6b365e2728e859) (tag `ginrose-26.0.6.0`).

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
sudo pacman -U ginrose-studio-bin-26.0.6.1-1-x86_64.pkg.tar.zst
sudo apt install ./ginrose-studio_26.0.6.1_amd64.deb
sudo dnf install ./ginrose-studio-26.0.6.1-1.x86_64.rpm
```
