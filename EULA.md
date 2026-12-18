# Ginrose End User License Agreement

Ginrose and Ginrose Studio are free software under the GNU General Public
License, version 3 or (at your option) any later version. The full text is in
[LICENSE](LICENSE). This agreement collects everything that comes on top of it:
the additional terms that section 7 of the GPL allows, the rules for the name
and logo, the credits a copy has to keep, the terms for the project's servers
and the rules for contributing.

You do not have to accept this agreement to run Ginrose, as section 9 of the
GPL says. It applies when you copy, change, share or package Ginrose, use its
name or logo, use the project's servers or contribute to it.

Below, "Ginrose" means Ginrose and Ginrose Studio, and "the project" means
[nunreasonable/ginrose](https://github.com/nunreasonable/ginrose).

## 1. Which versions

This agreement applies to Ginrose and Ginrose Studio versions released after
18 December 2026. Earlier versions stay under the GPL with the additional
terms in their own `COPYRIGHT` file. A later change to this agreement applies
only to the versions released after that change.

## 2. Additional terms

These are additional terms under section 7 of the GPL. They apply to every copy
of Ginrose and every work that contains its code, changed or not.

### 2.1 Credits (section 7(b))

- Keep every copyright notice and every note of who wrote or helped with the
  code, in the source files and in [CREDITS.md](CREDITS.md). You may add to
  them, but you may not remove them.
- Keep the credit lines on code that came from other projects, such as
  `Co-authored-by:` and `From <project> <commit>` in commit messages, when you
  carry those commits over. If you squash or rewrite history, move those lines
  into [CREDITS.md](CREDITS.md).
- A work that contains Ginrose's code says so where its users see it, in its
  README and in its about or help page:
  "Based on Ginrose (https://github.com/nunreasonable/ginrose)".

### 2.2 Origin (section 7(c))

- A changed version has to be marked as changed, and it may not say or suggest
  that it is an official build or that the project made or supports it.
- Official builds come only from the project's releases and from the stores
  and repositories that ship them unchanged (section 3.1).

### 2.3 Name and logo (section 7(e))

This license gives no rights to the names "Ginrose" and "Ginrose Studio",
their logos, icons and wordmarks (the images in `assets/`), or the
application IDs `me.daeese.apps.ginrose`, `me.daeese.apps.ginrose.player`,
`me.daeese.apps.ginrose.studio` and `me.daeese.apps.ginrose.studio.editor`.
You may use them only as section 3 allows.

### 2.4 What the GPL already asks

These are not additional terms, only a reminder. Every copy of Ginrose and
every work that contains its code must be free software under GPL-3.0-or-later
with these terms, and must come with its full source code.

## 3. Name and logo

### 3.1 Fine without asking

- Sharing the official builds unchanged, from the project's
  [releases](https://github.com/nunreasonable/ginrose/releases), the
  [ginrose-installer](https://github.com/nunreasonable/ginrose-installer) and
  [ginrose-studio](https://github.com/nunreasonable/ginrose-studio) archives or
  Flathub, including in software stores and distribution repositories.
- Building Ginrose from unchanged source, for yourself or for a distribution
  package, and calling it Ginrose. A distribution may change paths and build
  flags and add patches that do not change what Ginrose does, and keep the
  name.
- Saying a project works with, was based on, or was forked from Ginrose, in
  plain text, as long as it is clear that it is not Ginrose.
- Using the name and logo to write about Ginrose, review it or teach it.

### 3.2 Needs a new name

Anything changed beyond what a distribution needs to package it is a fork. A
fork has to use its own name, logo and application ID. That keeps people from
mistaking it for Ginrose and blaming one for the other.

Most of all, nothing may be called Ginrose, use its logo or use its
application ID if it:

- turns off, weakens or works around the check that Roblox runs exactly as
  Roblox signed it, or the check of the files and flags Ginrose writes. Ginrose
  Studio has no such check, because that is how it is made; that does not make
  a changed Ginrose acceptable. Ginrose's own asset overlay is not a way around
  the check: the client is still checked whole, and only cosmetic files that
  pass the overlay's checks go into a copy. Widening what the overlay accepts
  is a way around it;
- loads code into Roblox, or is made or advertised for cheating or exploiting;
- passes itself off as an official build.

Ginrose Studio lets its user load what they like into Roblox Studio on their
own machine. A build or fork that is made or advertised to do that for
cheating or exploiting is still covered by the second point.

### 3.3 Asking

For anything section 3 does not cover, open an issue at
[nunreasonable/ginrose](https://github.com/nunreasonable/ginrose/issues).

## 4. The project's servers

The forum and its API at daeese.me, and the other services the project runs,
are for official builds and for forks that keep section 3.2. A build that
breaks a point of section 3.2 may not use them. The project may block any
client that misuses them. These terms are about the servers, not about the
code: they do not limit what the GPL lets you do with the code.

## 5. Contributing

This section applies only to what is sent to the project. It does not apply to
forks.

- What you send is under GPL-3.0-or-later and this agreement, like the rest of
  Ginrose.
- Sign off each commit (`git commit -s`). The `Signed-off-by:` line says that
  you have the right to send that code under these terms, as the
  [Developer Certificate of Origin](https://developercertificate.org/) says.
- Code from another project keeps its author's credit (section 2.1) and has to
  be under a license that the GPL accepts.
- If you used an AI tool, say which one in the pull request. A person sends
  the change, has read and understood all of it, has tested it, and is
  responsible for it. Do not list AI tools as authors or co-authors.
- The project decides what it accepts.

## 6. Roblox

Ginrose is not affiliated with or endorsed by Roblox Corporation. It downloads
the official Roblox clients from Roblox, and your use of Roblox stays under
[Roblox's Terms of Use](https://en.help.roblox.com/hc/articles/115004647846).

## 7. No warranty

Ginrose comes with no warranty, as sections 15 and 16 of the GPL say.

## 8. When the terms are broken

If you break the GPL or the additional terms in section 2, your rights under
the GPL end as its section 8 says, and you get them back as section 8 says.
If you break section 3, the permission to use the name and logo ends for that
build.
