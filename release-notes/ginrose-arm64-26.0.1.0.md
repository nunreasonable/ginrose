The first build of Ginrose for ARM64 (aarch64) Linux, as a pre-release to try out.

It is built on GitHub's aarch64 machines, with nothing cross-compiled, but it has not run on ARM hardware yet. Reports of what works and what does not are welcome in the [issues](https://github.com/nunreasonable/ginrose/issues).

- **Ginrose** is the same as 26.0.5.1, apart from looking for the files of the machine's CPU.
- **Rosemary** is the same as in Ginrose Studio 26.0.6.0, built for aarch64.
- The install scripts do not take aarch64 yet: install from this release's files below.

Built from tag [ginrose-arm64-26.0.1.0](https://github.com/nunreasonable/ginrose/tree/ginrose-arm64-26.0.1.0) of nunreasonable/ginrose. Rosemary source: [nunreasonable/rosemary@ginrose-26.0.6.0](https://github.com/nunreasonable/rosemary/tree/3d548fcc3c10f8d7d00c59276c6b365e2728e859) (tag `ginrose-26.0.6.0`).

The Flatpak has Rosemary in it:

```sh
flatpak install --user ./me.daeese.apps.ginrose.aarch64.flatpak
```

Or a package:

```sh
sudo apt install ./ginrose_26.0.1.0_arm64.deb
sudo dnf install ./ginrose-26.0.1.0-1.aarch64.rpm
```

The packages and the tarball do not have Rosemary, and Ginrose's setup cannot download one for aarch64 yet. Put this release's `rosemary-ginrose-aarch64` on PATH as `rosemary` first:

```sh
install -Dm755 rosemary-ginrose-aarch64 ~/.local/bin/rosemary
```
