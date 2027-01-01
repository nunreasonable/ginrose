# Ginrose and Ginrose Studio from source, for Fedora, openSUSE and other RPM
# distributions. The crates come vendored in Source1, so the build needs no
# network: packaging/rpm/Makefile makes both sources (COPR runs it with
# "make srpm", where the network is allowed).

# The release profile is built without debug info.
%global debug_package %{nil}

Name:           ginrose
Version:        27.2.0.0
Release:        1%{?dist}
Summary:        Roblox launcher for Linux, built around Rosemary
# Ginrose is GPL-3.0-or-later; the rest are the statically linked crates'.
License:        GPL-3.0-or-later AND MIT AND Apache-2.0 AND Unicode-3.0 AND ISC AND BSD-3-Clause AND CDLA-Permissive-2.0
URL:            https://github.com/nunreasonable/ginrose
Source0:        %{url}/archive/refs/tags/v%{version}/%{name}-%{version}.tar.gz
Source1:        %{name}-%{version}-vendor.tar.xz
ExclusiveArch:  x86_64 aarch64

BuildRequires:  cargo >= 1.88
BuildRequires:  rust >= 1.88
BuildRequires:  gcc
BuildRequires:  pkgconfig(gtk4) >= 4.14
BuildRequires:  pkgconfig(libadwaita-1) >= 1.6
Recommends:     xdg-utils
%if 0%{?fedora}
# What a Rosemary that Ginrose downloads needs, as Fedora names it.
Suggests:       SDL3 >= 3.4
Suggests:       openal-soft
Suggests:       vulkan-loader
%endif

%description
Ginrose runs the official macOS Roblox client on Linux through Rosemary, a
macOS compatibility layer. It downloads the client straight from Roblox, keeps
it up to date, sets it up to run well and shows what you are playing on
Discord. The client is never modified, and Ginrose refuses to run one that
was.

Rosemary is not part of this package: Ginrose uses one on PATH, or downloads
one in its setup.

%package -n ginrose-studio
Summary:        Roblox Studio launcher for Linux, built around Rosemary
Recommends:     xdg-utils
%if 0%{?fedora}
Suggests:       SDL3 >= 3.4
Suggests:       openal-soft
Suggests:       vulkan-loader
Suggests:       webkitgtk6.0
Suggests:       glib-networking
%endif

%description -n ginrose-studio
Ginrose Studio runs the official macOS Roblox Studio on Linux through
Rosemary. It downloads Studio straight from Roblox and keeps it up to date,
and lets you set any FastFlag, environment variable or Rosemary build.

%prep
%autosetup -n %{name}-%{version}
tar -xJf %{SOURCE1}
mkdir -p .cargo
cat > .cargo/config.toml <<'CONFIG'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CONFIG

%build
export RUSTFLAGS="%{?build_rustflags}"
cargo build --release --offline --locked

%check
cargo test --release --offline --locked --lib

%install
packaging/install-files.sh ginrose target/release/ginrose %{buildroot} %{_prefix}
packaging/install-files.sh ginrose-studio target/release/ginrose-studio %{buildroot} %{_prefix}
# %%license puts them where the distribution keeps licenses.
rm -r %{buildroot}%{_datadir}/licenses

%files
%license LICENSE
%doc README.md
%{_bindir}/ginrose
%{_datadir}/applications/me.daeese.apps.ginrose.desktop
%{_datadir}/applications/me.daeese.apps.ginrose.player.desktop
%{_datadir}/applications/com.roblox.RobloxPlayer.desktop
%{_datadir}/icons/hicolor/*/apps/me.daeese.apps.ginrose.png
%{_datadir}/metainfo/me.daeese.apps.ginrose.metainfo.xml

%files -n ginrose-studio
%license LICENSE
%{_bindir}/ginrose-studio
%{_datadir}/applications/me.daeese.apps.ginrose.studio.desktop
%{_datadir}/applications/me.daeese.apps.ginrose.studio.editor.desktop
%{_datadir}/applications/com.Roblox.RobloxStudio.desktop
%{_datadir}/icons/hicolor/*/apps/me.daeese.apps.ginrose.studio.png
%{_datadir}/metainfo/me.daeese.apps.ginrose.studio.metainfo.xml

%changelog
* Sat Jan 02 2027 nunreasonable <rafaelpasquarella@gmail.com> - 27.2.0.0-1
- A new launcher window, with a side bar and a search for the settings
- AMD FSR upscaling and frame generation
- Keep memory from climbing by gigabytes in long sessions
- Record the microphone whole with PipeWire's larger blocks
- Show the game on a 3D screen in a VR headset, experimental
- Do not crash as a window closes where the desktop takes window icons

* Sun Dec 27 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.6.0-1
- An update button for the launcher, for installs that no package owns
- Game controllers: the launcher works with one, and Roblox vibrates it
- With DLSS, draw glass, decals and chat bubbles behind what is in front
- Clear the test channel Roblox put the account on before each launch
- Do not stop recompiling Roblox when it closes, on ARM

* Tue Dec 22 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.5.1-1
- Fix the crash in games that show ads
- With DLSS, draw outlines around characters where the characters are

* Tue Dec 22 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.5.0-1
- ginrose-rosemary 26.1.5.0, on Rosemary 0.6.1
- Optional DLSS support, experimental and off until turned on
- NVIDIA Smooth Motion and a microphone choice in the launcher
- The launcher follows the desktop's light or dark preference
- On ARM, the Roblox client that Rosemary can run there

* Fri Dec 18 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.4.0-1
- ginrose-rosemary 26.1.4.0, on Rosemary 0.6.0: Roblox opens again
- Light text on the launcher's dark grounds on every desktop
- Uninstall on the first tab
- The license's additional terms, name rules and credits in EULA.md and CREDITS.md

* Tue Dec 15 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.3.1-1
- An Uninstall button in System that removes Ginrose and everything it saved
- ginrose-rosemary 26.1.3.1

* Mon Dec 14 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.3.0-1
- A performance panel over the game, hidden or shown with Shift + F12
- The Debian packages recommend SDL3, OpenAL and Vulkan

* Fri Dec 11 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.2.0-1
- ginrose-rosemary comes from its own releases, so its fixes need no new Ginrose
- A version picker for ginrose-rosemary, and an offer to update it as the launcher opens

* Fri Dec 11 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.1.1-1
- A December look with snow
- Translating Metal on its own thread is faster with this ginrose-rosemary
- The hand over a button no longer flickers back to the arrow
- The Nix package runs the Rosemary it builds, and a Rosemary that cannot start says so
- Switches for more stack in web windows and fewer retains on the Metal thread

* Wed Dec 09 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.1.0-1
- Rose briar background and dark colors; Ginrose Studio in azure
- The dev build of ginrose-rosemary as a Rosemary source
- Switches for the performance cores, faster shader math and symbol keys by layout
- Ginrose Studio gets the same tabs as Ginrose and a launch wrapper

* Mon Dec 07 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.1.0.0-1
- A new launcher window with tabs by subject, a Stop button and Roblox upkeep buttons
- Choice of the GPU that runs Roblox
- ginrose-rosemary, Ginrose's own Rosemary, is the recommended one
- A diagnostic to copy from the window

* Sun Dec 06 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.0.7.1-1
- An optional asset overlay lets checked cosmetic files, such as skyboxes, replace Roblox's own

* Fri Dec 04 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.0.7.0-1
- Rosemary from newer upstream work, with less work for each frame
- Roblox's menu bar helper is closed once the game is closed
- The setup's advanced page recommends a longer wait before sleeping

* Sat Nov 28 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.0.6.0-1
- Rosemary from newer upstream work
- Roblox Studio no longer crashes when its Properties panel is scrolled

* Thu Nov 26 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.0.5.1-1
- Helper programs are started by their full path, so the launcher opens on FreeBSD

* Mon Nov 23 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.0.5.0-1
- Rosemary from newer upstream work, with dialogs floating on tiling compositors
- Two more Rosemary settings allowed in the extra environment

* Fri Nov 20 2026 nunreasonable <rafaelpasquarella@gmail.com> - 26.0.4.0-1
- Versions are numbered by year from here on
- Optional operating system name in the Discord status

* Thu Nov 19 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.9-1
- FreeBSD builds of Ginrose and Rosemary
- Rosemary moves to the latest upstream main

* Wed Nov 18 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.8-1
- Rosemary moves to the latest upstream main

* Fri Nov 13 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.7-1
- Studio drags stay with the view they started in
- Ctrl acts as Command in every Studio shortcut

* Mon Nov 09 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.6-1
- Optional server location toast over the game
- Rosemary rebased on upstream main

* Sun Nov 08 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.5-1
- The Roblox and Rosemary downloads finish on slower connections

* Fri Nov 06 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.4-1
- The rosemary command reports a configuration it could not save

* Fri Nov 06 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.3-1
- Presented handlers run when the frame is on screen, without holding back presentation

* Thu Nov 05 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.2-1
- Rosemary with smoother frame pacing and Wayland pointer warps

* Sat Oct 31 2026 nunreasonable <rafaelpasquarella@gmail.com> - 0.3.1-1
- Native packages
