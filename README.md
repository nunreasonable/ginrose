<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/ginrose-wordmark-light.png">
    <img alt="Ginrose" src="assets/ginrose-wordmark.png" width="320">
  </picture>
</p>

<p align="center">A Roblox launcher for Linux, built around <a href="https://github.com/microlift/rosemary">Rosemary</a>, and <a href="#ginrose-studio">Ginrose Studio</a>, the same for Roblox Studio.</p>

<p align="center"><a href="https://flatpark.org/apps/me.daeese.apps.ginrose/"><img alt="Get it on FlatPark" src="https://flatpark.org/badges/get-it-on-flatpark.svg" height="56"></a> <a href="https://apps.daeese.me/ginrose/forum/"><img alt="Ask and report on the Ginrose Forum" src="assets/forum-badge.svg" height="56"></a> <a href="https://discord.gg/5B8WUhj9eV"><img alt="Get help on the Ginrose Discord server" src="assets/discord-badge.svg" height="56"></a></p>

> [!IMPORTANT]
> ## Status
>
> Ginrose and Ginrose Studio have regular releases for Linux and FreeBSD
> (x86_64). They are tested most on Fedora with an NVIDIA card; other distros,
> desktops and GPUs get less testing. Rosemary changes fast, and so does
> running Roblox on it: expect things to break between versions now and then.
>
> **This project can stall at any moment.** It is kept up in spare time, so
> releases, fixes and answers to issues may stop without notice. It is shared
> as it is, with no promise of support.
>
> Ginrose is for playing Roblox as Roblox ships it. It is not a tool for
> exploits or cheating, and requests for that will be closed.

Ginrose runs the official macOS Roblox client on Linux through Rosemary, a
macOS compatibility layer. It downloads the client straight from Roblox, keeps
it up to date, sets it up to run well, and shows what you are playing on
Discord. The client itself is never modified: no patches, no injected code.
The only file Ginrose writes inside it is `ClientAppSettings.json`, the one
Roblox reads local settings from. With the asset overlay on (below), Roblox
runs from a copy made of hard links to the checked client, with your
cosmetic files put in after Ginrose has checked and rewritten them.

## Features

- **Updates** the macOS client from Roblox's own CDN before each launch.
- **Uncapped frame rate.** The Mac client locks to the monitor's refresh rate
  and its menu stops at 240; Ginrose lifts both.
- **FastFlags from Roblox's allowlist only**, with a one-click preset that
  turns off anti-aliasing and grass. Flags off the allowlist do nothing in the
  current client, so Ginrose does not offer them.
- **Per-game profiles**: graphics level, frame cap and flags applied when a
  link names that game.
- **Your own Discord Rich Presence**: game name, creator, icon, time played
  and a button to the game page. Games that send status through the
  BloxstrapRPC convention can set their own text and images.
- **Server location**, off by default: where the server you join is, shown
  for a few seconds over the game. Ginrose asks ipinfo.io about the server's
  address (needs ginrose-rosemary, below).
- **Game controllers**: use the launcher with one (D-pad or left stick to
  move, A to press, B to go back, the shoulder buttons to change tabs, Start
  to play), and see which ones are connected in System.
- **GPU choice** on machines with more than one. Ginrose names the card to
  ginrose-rosemary and limits Vulkan to that card's driver, so the choice
  also holds with the official Rosemary when the cards are from different
  vendors.
- **Machine checks** before launching: a GPU handed to a virtual machine, a
  chosen GPU that is not there, and a video wallpaper (mpvpaper) that keeps
  decoding behind the game.
- **Asset overlay**, off by default: your own skybox, cursors, interface
  images, fonts and the three interface sounds, like Bloxstrap's mods and
  Sober's `asset_overlay`. Put the files in `~/.local/share/ginrose/asset_overlay/`
  with the paths they have in the client's `Contents/Resources` (for example
  `PlatformContent/pc/textures/sky/sky512_bk.tex`). Only replacements of
  cosmetic files are taken. Before each launch Ginrose reads every file whole,
  in a process with limits on memory and time: the type must match Roblox's
  file by content, a strict parser must account for every byte, a fixed list
  of signs of programs, archives and scripts must not match, and PNG, DDS
  and font files are written again by Ginrose. Meshes, shaders, scripts,
  settings, effect, terrain and material textures and game sounds are never
  replaced, since they can give an advantage. **Games and files**, **Your own
  files** and `ginrose overlay check` list what was taken and why the rest was
  not.
- **Copy and paste with Ctrl.** The Mac client expects Command, which most
  Linux desktops keep for themselves.
- Opens the **Play buttons on roblox.com**, and gives the Roblox window its
  icon in taskbars and docks.
- **Themes.** Rose, Juniper, Lemon, Hibiscus and Sloe each have four colors and
  a plant that grows in the window, with a dark side and a light one. In
  **Appearance** you can copy one and change its colors, its plant or the
  picture behind Play, and write your own CSS (GTK's), applied as you type.
  Your themes are JSON files in `~/.config/ginrose/themes/`, to share or keep;
  `ginrose theme off` goes back to Rose if one leaves the window unusable.
- **Settings by subject**, in a bar at the left, with a search (Ctrl+F). Play
  turns into Stop while Roblox runs. System updates the launcher
  itself (an install in your home folder; a package is updated as it was
  installed), updates, verifies and repairs Roblox, downloads or updates
  Rosemary, and copies a diagnostic
  for bug reports (`ginrose status` prints the same), with your home folder
  shown as `~` and no tokens.

## Install

Ginrose is not on Flathub yet. Its official builds are this repository's
[releases](https://github.com/nunreasonable/ginrose/releases): Ginrose's are
tagged `vAA.X.Y.Z`, Ginrose Studio's `studio-vAA.X.Y.Z`. The Flatpak needs
[Flatpak](https://flatpak.org/setup/) and an x86_64 or aarch64 (ARM64) computer:

```sh
curl -fsSL https://raw.githubusercontent.com/nunreasonable/ginrose/main/install-flatpak.sh | sh
```

The script downloads the latest Ginrose release, checks it against
`SHA256SUMS`, installs the GNOME 51 runtime from Flathub and installs Ginrose
for your user, without root. Run it again to update; the launcher says when a
release is out, in **System**. To remove Ginrose, run
`flatpak uninstall --user me.daeese.apps.ginrose`; its data stays in
`~/.var/app/me.daeese.apps.ginrose` until you delete that folder.

However it was installed, **Uninstall**, on the first tab, deletes Roblox, the
prefix, the settings, the logs and the menu entries. It removes a program
installed in your home folder too. For a package or the Flatpak, it then shows
the command that removes the program.

By hand: download `me.daeese.apps.ginrose.flatpak` and `SHA256SUMS` from the
latest Ginrose release, then:

```sh
sha256sum -c --ignore-missing SHA256SUMS
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.gnome.Platform//51
flatpak install --user me.daeese.apps.ginrose.flatpak
```

The Flatpak comes with ginrose-rosemary, Ginrose's fork of Rosemary
([nunreasonable/ginrose-rosemary](https://github.com/nunreasonable/ginrose-rosemary)): upstream
[main](https://github.com/microlift/rosemary) plus Ginrose's open pull
requests. Upstream already has microphone input for voice chat and lets Ctrl
stand in for Command in copy and paste. On top of that, one change
[keeps the mouse cursor in sync](https://github.com/microlift/rosemary/pull/165)
after switching windows, others let drag and drop work between an app's own
windows, keep an idle app from polling its run loop every 2 ms and draw the
server location notice over the game. It also plays video in experiences:
H.264 is decoded on the GPU (Vulkan, VA-API or CUDA) and the AAC sound on the
CPU, both through FFmpeg 8, which the Flatpak gets from the runtime's codecs
extension. Without a usable FFmpeg, video stays
blank instead of crashing. The setup downloads Roblox on the first run.

To have it open the Play buttons on roblox.com when another app already does,
run once:

```sh
xdg-mime default me.daeese.apps.ginrose.player.desktop x-scheme-handler/roblox-player x-scheme-handler/roblox
```

### Native packages

Each Ginrose release also has the official build as a tarball, and as an Arch, Debian and RPM
package. They need glibc 2.39, GTK 4.14 and libadwaita 1.6 or newer. To
install the tarball, unpack it and run `sudo ./install-files.sh /` in its folder.

```sh
sudo pacman -U ginrose-bin-<version>-1-x86_64.pkg.tar.zst   # Arch
sudo apt install ./ginrose_<version>_amd64.deb              # Debian, Ubuntu
sudo dnf install ./ginrose-<version>-1.x86_64.rpm           # Fedora
```

On an aarch64 (ARM64) computer the tarball, the Flatpak (`.aarch64.flatpak`)
and the Debian and RPM packages are built for it too (`_arm64.deb`,
`.aarch64.rpm`), and so is ginrose-rosemary (`rosemary-ginrose-aarch64`);
Arch Linux has no aarch64 build. They are built on GitHub's ARM machines and
have not been tried on ARM hardware yet.

A native install downloads ginrose-rosemary in **System**, from its own
[releases](https://github.com/nunreasonable/ginrose-rosemary/releases): a
Rosemary fix comes out without a new Ginrose. Pick **Newest** to be offered
each new release as the launcher opens, or a version to keep it. A release
that needs a newer Ginrose says so in the list. The Flatpak runs the Rosemary
it comes with.

[`packaging/`](packaging) also has recipes that build from source for Arch,
Fedora and openSUSE, NixOS and Gentoo. See
[packaging/README.md](packaging/README.md) for what each one needs.

### FreeBSD

Flatpak doesn't run on FreeBSD, so Ginrose is installed natively there. Each
release has FreeBSD builds of Ginrose and of ginrose-rosemary, the files whose
names end in `-freebsd`. Install them for your user:

```sh
sudo pkg install gtk4 libadwaita sdl3 curl mesa-libs dejavu
fetch -o - https://raw.githubusercontent.com/nunreasonable/ginrose/main/install.sh | sh -s -- --with-rosemary
```

They're built on the oldest FreeBSD release still supported, and run on that
release and later ones. Vulkan needs the GPU's driver: `nvidia-driver` with an
NVIDIA card, or `mesa-dri` with AMD or Intel. GTK needs at least one font,
which FreeBSD's `gtk4` package doesn't bring: without one, Ginrose's window has
no text at all (`dejavu` above is enough). FreeBSD support is newer than
Linux's, both in Rosemary and in Ginrose, so expect rough edges.

### OpenBSD

Ginrose builds and opens on OpenBSD, and each release has an OpenBSD build of
it, the file whose name ends in `-openbsd`. Rosemary does not run on OpenBSD
yet, though, so Roblox cannot be played there: the setup says so, and the
install script refuses `--with-rosemary`. The build is for the OpenBSD release
it was made on (8.0 for now), as OpenBSD runs a program only on that release.

```sh
doas pkg_add gtk+4 libadwaita curl
ftp -o - https://raw.githubusercontent.com/nunreasonable/ginrose/main/install.sh | sh
```

### Building the Flatpak

```sh
tools/flatpak.sh path/to/rosemary --install
tools/flatpak.sh --studio path/to/rosemary --install    # Ginrose Studio
```

### Native build

From this source, for your user, with Rust and the GTK 4 and libadwaita
development files installed:

```sh
./install.sh --source
./install.sh --source --studio    # Ginrose Studio
```

## Discord

Rich Presence works out of the box while the Discord app is open: it shows the
game you're in, its icon, how long you've been playing and a link to it.

For help with Ginrose or Ginrose Studio, join the
[Discord server](https://discord.gg/5B8WUhj9eV) or ask on the
[forum](https://apps.daeese.me/ginrose/forum/). Report bugs in the
[issues](https://github.com/nunreasonable/ginrose/issues), with the log.

## Commands

```
ginrose                 the launcher (the setup on the first run)
ginrose setup           run the setup again
ginrose launch [link]   start Roblox, joining the game a link names
ginrose update          download the current Roblox
ginrose rosemary PATH   use a Rosemary binary you built
ginrose status          a diagnostic: the system, GPUs, Rosemary, Roblox and settings
ginrose overlay check   check the asset overlay's files
```

Roblox puts some accounts on a deployment channel other than LIVE and
force-updates them to that channel's build, which can't be done inside
Rosemary. Ginrose clears that channel before each launch, so Roblox starts
with the LIVE build. To follow the channel instead, write its name, as
Roblox's logs show it, to `~/.config/ginrose/channel` (or set
`GINROSE_CHANNEL`), then run `ginrose update`. Roblox refuses this for
private channels. Remove the file once the account is back on LIVE.

## More frames per second

Recommended: turn on **Wait longer before sleeping** in **Frame rate**,
under Processor (the setup's Advanced page has it too). In
`~/.config/ginrose/config.json` (Flatpak:
`~/.var/app/me.daeese.apps.ginrose/config/ginrose/config.json`) it is
`"longer_spin": true`, which sets `ROSEMARY_ULOCK_SPINS=10000`.

A thread that waits for another one then spins a little longer before it
sleeps. In games that run far above the refresh rate this gave about 30% more
frames per second on one test machine, for a little more CPU. It needs
ginrose-rosemary built after December 3, 2026; older builds ignore it.

## Ginrose Studio

<p align="center">
  <img alt="Ginrose Studio" src="assets/ginrose-studio-wordmark.png" width="200">
</p>

Ginrose Studio runs the official macOS Roblox Studio through Rosemary, the way
Ginrose runs the player. The [status](#status) above applies to it too. It is
built from the same code, as a second program, `ginrose-studio`, with its own
app ID (`me.daeese.apps.ginrose.studio`), its own folders
(`~/.config/ginrose-studio`, `~/.local/share/ginrose-studio` and so on) and
its own Rosemary prefix. Nothing is shared with Ginrose.

It differs from Ginrose where an editor needs it to:

- **No checks on what runs.** Studio is not checked against Roblox's
  signature before it starts, and neither is the prefix. If something breaks,
  **Repair** (or `ginrose-studio repair`) downloads Studio again and puts the
  prefix's system files back.
- **Any FastFlag**, typed as `Name=Value` or pasted as a JSON list, written as
  given into `ClientAppSettings.json` in Studio's bundle, which Studio reads
  as it starts.
- **Any environment variable**, `ROSEMARY_*`, `DYLD_*` and Vulkan layers
  included, set after Ginrose Studio's own so yours win.
- **Any Rosemary**, even in the Flatpak (it has to run inside it), and extra
  arguments for Studio.
- **Links from the website**: "Edit in Studio" (`roblox-studio:`) starts a
  Studio for that place, as the helper inside Studio does on a Mac, and the
  browser login (`roblox-studio-auth:`) goes back to the Studio that asked
  for it. Studio's browser login needs Ginrose Studio to be the program that
  opens these links.
- **Ctrl as Command** in every shortcut, as in Studio on Windows: Ctrl+1 to 4
  pick the tools, Ctrl+S saves and Ctrl-click adds to a selection. Super
  becomes Control. It can be turned off in the settings.
- Buttons to open Studio's **plugins folder** and the prefix's **Documents**.
- One instance: a second `ginrose-studio` passes what it was given to the
  first, which is what lets a login link reach the running Studio.
- No Discord status, frame cap or per-game profiles; those are for playing.

Its releases are tagged `studio-vAA.X.Y.Z` in this repository's
[releases](https://github.com/nunreasonable/ginrose/releases), with the same
kinds of files as Ginrose's. The Flatpak:

```sh
curl -fsSL https://raw.githubusercontent.com/nunreasonable/ginrose/main/install-flatpak.sh | sh -s -- --studio
```

To remove it, run `flatpak uninstall --user me.daeese.apps.ginrose.studio`.

On FreeBSD it is installed natively, as Ginrose is. Studio's start page and
login need WebKitGTK 6, which Rosemary loads:

```sh
sudo pkg install gtk4 libadwaita sdl3 curl mesa-libs dejavu webkit2-gtk_60 glib-networking
fetch -o - https://raw.githubusercontent.com/nunreasonable/ginrose/main/install.sh | sh -s -- --studio --with-rosemary
```

The Flatpak (`me.daeese.apps.ginrose.studio`) has Ginrose's permissions,
without Discord's socket and with your home folder, so Studio can open and
save places, plugins and Rojo projects wherever you keep them. To have it open
Studio's links when another app already does:

```sh
xdg-mime default me.daeese.apps.ginrose.studio.editor.desktop x-scheme-handler/roblox-studio x-scheme-handler/roblox-studio-auth
```

```
ginrose-studio                  the launcher (the setup on the first run)
ginrose-studio setup            run the setup again
ginrose-studio launch [link]    start Studio, opening a roblox-studio: link,
                                a roblox-studio-auth: login or a place file
ginrose-studio update           download the current Roblox Studio
ginrose-studio repair           download Studio again and repair the prefix
ginrose-studio rosemary PATH    use a Rosemary binary you built
ginrose-studio install-desktop  menu entries (--default: also Studio's links)
ginrose-studio status           a diagnostic: what is installed, where, and what runs
```

## Credits

The full list is in [CREDITS.md](CREDITS.md).

- [Rosemary](https://github.com/microlift/rosemary) does the hard part:
  running macOS programs on Linux.
- [Nutmeg](https://github.com/frolleks/nutmeg) showed how a Rosemary
  bootstrapper fits together.
- The BloxstrapRPC message format comes from
  [Bloxstrap](https://github.com/bloxstraplabs/bloxstrap).

## License

Ginrose is free software under the GNU General Public License, version 3 or
later, with the additional terms in [EULA.md](EULA.md); see
[COPYRIGHT](COPYRIGHT) and [LICENSE](LICENSE). Rosemary is GPL-3.0 as well.
Versions released up to 18 December 2026 keep the license they were released
with.

In short: every copy and every work with Ginrose's code stays free software,
keeps the credits in [CREDITS.md](CREDITS.md) and says it is based on Ginrose.
The names "Ginrose" and "Ginrose Studio", their logos and their application IDs
are not covered by the license: a version that turns off the check that Roblox
runs as Roblox signed it, or changes Ginrose beyond what a distribution needs,
has to go by its own name. See section 3 of [EULA.md](EULA.md).

### Official builds

Official builds come only from this repository's
[releases](https://github.com/nunreasonable/ginrose/releases) (and Flathub,
once they are there). Releases up to Ginrose 26.0.5.1 and Ginrose Studio
26.0.6.0 were also published in the
[ginrose-installer](https://github.com/nunreasonable/ginrose-installer) and
[ginrose-studio](https://github.com/nunreasonable/ginrose-studio) archives. Ginrose's refuse to start a modified Roblox client.
A build from somewhere else, or a fork that drops that check, is not Ginrose,
whatever it calls itself. Ginrose Studio has no such check by design; an
official build of it is still only one from those places.

Each release can be checked against this source: see
[Verifying a release](#verifying-a-release).

Ginrose is not affiliated with or endorsed by Roblox Corporation.

### Verifying a release

Releases are built reproducibly: the toolchain is pinned in
`rust-toolchain.toml`, and builds drop machine-specific paths. To check that a
release's binary really comes from this source, rebuild its tag and compare:

```sh
tools/verify-release.sh v26.0.5.1          # Ginrose
tools/verify-release.sh studio-v26.0.6.0   # Ginrose Studio
```

It downloads the release, checks it against `SHA256SUMS`, builds the tag and
compares the released binary with the one it built.
