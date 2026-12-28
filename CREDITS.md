# Credits

Section 2.1 of [EULA.md](EULA.md) asks every copy of Ginrose and every work
that contains its code to keep this file. You may add to it, but you may not
remove from it.

## Ginrose

- **nunreasonable** (DAEESE): author and maintainer.
- **rubenmarcus**: fixes to the `rosemary` command's config errors.

The full list of who changed what is in the git history of
[nunreasonable/ginrose](https://github.com/nunreasonable/ginrose).

## ginrose-rosemary

Ginrose runs Roblox with
[ginrose-rosemary](https://github.com/nunreasonable/ginrose-rosemary), a fork
of Rosemary under the GPL-3.0. Besides the Rosemary authors, it carries work
from:

- **aubree** and **CatPieLeaf**, from
  [QuadraHQ/rosemary-fork](https://github.com/QuadraHQ/rosemary-fork). Their
  commits keep a `Co-authored-by:` line and a `From QuadraHQ/rosemary-fork
  <commit>` line.
- **frolleks**, the `WKWebViewConfiguration` media types.

## Projects Ginrose builds on

- [Rosemary](https://github.com/microlift/rosemary) and
  [its contributors](https://github.com/microlift/rosemary/graphs/contributors)
  do the hard part: running macOS programs on Linux.
- [Nutmeg](https://github.com/frolleks/nutmeg), by frolleks, showed how a
  Rosemary bootstrapper fits together.
- [Bloxstrap](https://github.com/bloxstraplabs/bloxstrap) made the BloxstrapRPC
  message format.
- Sober's `asset_overlay` and Bloxstrap's mods were the model for the asset
  overlay.

## AMD FSR

ginrose-rosemary contains AMD FidelityFX Super Resolution 3.1, from the
[FidelityFX SDK](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK),
copyright Advanced Micro Devices, Inc., under the MIT license. Its text is in
ginrose-rosemary's `crates/metal/src/framegen/fsr/LICENSE.txt`. Ginrose is not
affiliated with AMD or endorsed by it.

## NVIDIA DLSS

NVIDIA DLSS belongs to NVIDIA. Ginrose is not affiliated with NVIDIA or
endorsed by it, and does not come with DLSS: a player who turns it on
downloads it from NVIDIA, under NVIDIA's own license.
