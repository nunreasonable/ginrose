//! The asset overlay: files the user puts in `asset_overlay/` to replace some
//! of Roblox's own, such as the skybox, as Bloxstrap's mods and Sober's
//! `asset_overlay` do.
//!
//! The signed client is never changed. Each launch runs a copy made of hard
//! links to the checked client, with the accepted files copied in. A file is
//! accepted only when:
//!
//! - its path is on the cosmetic list below and Roblox has a file there;
//! - its content is the same format as Roblox's file, by its bytes, not its
//!   name;
//! - a strict parser reads every byte of it, and nothing in it is on the
//!   list in `suspicious.rs`;
//! - for PNG, DDS and fonts, Ginrose writes the file again, so what Roblox
//!   reads is Ginrose's file, not the user's.
//!
//! Each file is checked in a child process with limits on its memory and its
//! time, so that a file made to stop a parser cannot stop Ginrose.

mod dds;
mod font;
mod jpeg;
mod ogg;
mod play;
pub(crate) mod png;
mod suspicious;

use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::paths;

pub use play::{build_play, verify_play};

type Check<T = ()> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Dds,
    Png,
    Jpeg,
    Ogg,
    Font,
}

impl Format {
    /// The largest file Ginrose reads in this format.
    fn limit(self) -> u64 {
        match self {
            Format::Dds => 24 << 20,
            Format::Png => 16 << 20,
            Format::Jpeg => 8 << 20,
            Format::Ogg => 8 << 20,
            Format::Font => 16 << 20,
        }
    }

    /// The format of `bytes`, by their first bytes only.
    fn of(bytes: &[u8]) -> Option<Format> {
        if bytes.starts_with(b"DDS ") {
            Some(Format::Dds)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            Some(Format::Jpeg)
        } else if bytes.starts_with(b"OggS") {
            Some(Format::Ogg)
        } else if bytes.starts_with(b"\x00\x01\x00\x00") || bytes.starts_with(b"OTTO") {
            Some(Format::Font)
        } else {
            None
        }
    }
}

/// Paths the overlay never replaces, with the reason shown to the user. The
/// first match wins, before the cosmetic list.
const REFUSED: &[(&str, &str)] = &[
    (".mesh", "meshes can change what a player sees or hits"),
    (
        "shaders/",
        "shaders are code that runs on the graphics card",
    ),
    (
        ".shaders",
        "shaders are code that runs on the graphics card",
    ),
    (".rbxm", "models and places can carry scripts"),
    (".rbxl", "models and places can carry scripts"),
    (".lua", "scripts are code"),
    (".luau", "scripts are code"),
    (".js", "scripts are code"),
    ("LuaPackages/", "scripts are code"),
    ("scripts/", "scripts are code"),
    ("configs/", "settings files can change how the game plays"),
    (".json", "settings files can change how the game plays"),
    (
        "localization/",
        "translations are data the client reads as code",
    ),
    (
        "translations/",
        "translations are data the client reads as code",
    ),
    (
        "particles/",
        "effect textures can hide or show things in a game",
    ),
    (
        "terrain/",
        "terrain and material textures can hide or show things in a game",
    ),
    (
        "textures/plastic/",
        "terrain and material textures can hide or show things in a game",
    ),
    (
        "textures/water/",
        "terrain and material textures can hide or show things in a game",
    ),
    ("models/", "models can change what a player sees or hits"),
    ("places/", "models and places can carry scripts"),
    (
        "avatar/",
        "avatar files can change what a player sees or hits",
    ),
    ("animations/", "animations can change what a player sees"),
    (
        "content/sounds/",
        "game sounds can tell a player things others cannot hear",
    ),
];

/// The cosmetic files: a path prefix, the file name ending (lowercase) and
/// the format that file must be.
const ALLOWED: &[(&str, &str, Format)] = &[
    ("PlatformContent/pc/textures/sky/", ".tex", Format::Dds),
    ("ExtraContent/textures/sky/", ".png", Format::Png),
    ("content/sky/sun.jpg", "", Format::Jpeg),
    ("content/sky/moon.jpg", "", Format::Jpeg),
    ("content/textures/", ".png", Format::Png),
    ("PlatformContent/pc/textures/ui/", ".png", Format::Png),
    ("ExtraContent/textures/ui/", ".png", Format::Png),
    ("ExtraContent/textures/ui/", ".jpg", Format::Jpeg),
    ("content/fonts/", ".ttf", Format::Font),
    ("content/fonts/", ".otf", Format::Font),
    ("content/sounds/ouch.ogg", "", Format::Ogg),
    ("content/sounds/oof.ogg", "", Format::Ogg),
    ("content/sounds/volume_slider.ogg", "", Format::Ogg),
];

/// A path relative to `Contents/Resources`, in the simplest form: plain
/// ASCII names joined by `/`.
fn path_shape(path: &str) -> Check {
    if path.is_empty() || path.len() > 1024 {
        return Err("the path is too long".into());
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.len() > 255 {
            return Err("the path has an empty, `.` or `..` part".into());
        }
        if !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _.()-@".contains(&b))
        {
            return Err(
                "the name has a character other than letters, digits, space and _.()-@".into(),
            );
        }
    }
    Ok(())
}

/// The format the overlay accepts at `path`, or why it accepts nothing there.
fn format_at(path: &str) -> Check<Format> {
    path_shape(path)?;
    let allowed = ALLOWED.iter().find(|(prefix, ending, _)| {
        if ending.is_empty() {
            path == *prefix
        } else {
            path.starts_with(prefix) && path.to_ascii_lowercase().ends_with(ending)
        }
    });
    // An allowed sound is named whole, so it wins over the sounds folder.
    if let Some((_, "", format)) = allowed {
        return Ok(*format);
    }
    let lower = path.to_ascii_lowercase();
    if let Some((_, reason)) = REFUSED
        .iter()
        .find(|(part, _)| lower.contains(&part.to_ascii_lowercase()))
    {
        return Err(format!("not replaceable: {reason}"));
    }
    allowed
        .map(|(_, _, format)| *format)
        .ok_or_else(|| "not on the list of cosmetic files".into())
}

/// Read a whole file from the overlay, refusing anything but a plain file
/// with one name: no link, no device, no pipe. `root` and each folder down to
/// the file must be real folders.
fn read_overlay(root: &Path, path: &str, limit: u64) -> Check<Vec<u8>> {
    let mut at = root.to_path_buf();
    let parts: Vec<&str> = path.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        at.push(part);
        let meta = std::fs::symlink_metadata(&at).map_err(|e| e.to_string())?;
        let last = i + 1 == parts.len();
        if meta.file_type().is_symlink() || (!last && !meta.is_dir()) {
            return Err("the path goes through a link".into());
        }
    }
    let before = std::fs::symlink_metadata(&at).map_err(|e| e.to_string())?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&at)
        .map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a plain file".into());
    }
    if meta.nlink() != 1 {
        return Err("the file has more than one name (a hard link)".into());
    }
    if (meta.dev(), meta.ino()) != (before.dev(), before.ino()) {
        return Err("the file was swapped while Ginrose read it".into());
    }
    if meta.len() == 0 || meta.len() > limit {
        return Err(format!(
            "the file is empty or larger than {} MiB",
            limit >> 20
        ));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 != meta.len() {
        return Err("the file changed while Ginrose read it".into());
    }
    Ok(bytes)
}

/// Check `input` as a replacement for `original`; returns the bytes Roblox
/// gets.
fn check_bytes(format: Format, input: &[u8], original: &[u8]) -> Check<Vec<u8>> {
    if Format::of(original) != Some(format) {
        return Err("Roblox's own file is not the format Ginrose expects there".into());
    }
    match Format::of(input) {
        Some(found) if found == format => {}
        Some(found) => {
            return Err(format!(
                "the file is {found:?}, not {format:?} like Roblox's"
            ));
        }
        None => return Err(format!("the file is not {format:?}")),
    }
    suspicious::whole(input)?;
    let output = match format {
        Format::Dds => dds::rebuild(input, original)?,
        Format::Png => png::rebuild(input, original)?,
        Format::Jpeg => jpeg::check(input).map(|()| input.to_vec())?,
        Format::Ogg => ogg::check(input, original).map(|()| input.to_vec())?,
        Format::Font => font::rebuild(input)?,
    };
    suspicious::whole(&output)?;
    Ok(output)
}

/// Check one overlay file and return the bytes Roblox gets. Runs in the
/// child process (`ginrose overlay-scan`).
fn check_file(resources: &Path, root: &Path, path: &str) -> Check<Vec<u8>> {
    let format = format_at(path)?;
    let original_at = resources.join(path);
    let original_meta = std::fs::symlink_metadata(&original_at).map_err(|_| {
        "Roblox has no file at this path; the overlay only replaces files".to_string()
    })?;
    if !original_meta.is_file() {
        return Err("Roblox has no plain file at this path".into());
    }
    let input = read_overlay(root, path, format.limit())?;
    let original = std::fs::read(&original_at).map_err(|e| e.to_string())?;
    check_bytes(format, &input, &original)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What the last scan found.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Manifest {
    /// The Roblox upload the files were checked against.
    pub upload: String,
    /// Accepted files: path → its entry.
    pub accepted: BTreeMap<String, Accepted>,
    /// Refused files: path → the reason.
    pub refused: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Accepted {
    /// SHA-256 of the user's file.
    pub input: String,
    /// SHA-256 of the file Roblox gets, kept in `overlay-accepted/`.
    pub output: String,
}

impl Manifest {
    fn file() -> PathBuf {
        paths::overlay_accepted().join("overlay.json")
    }

    pub fn load() -> Manifest {
        std::fs::read(Self::file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save(&self) -> Check {
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(Self::file(), text).map_err(|e| e.to_string())
    }
}

/// The overlay's files, relative to its root. Links, pipes and other
/// non-files are listed too, so that the check refuses them by name.
fn list(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let relative = relative.to_string_lossy().into_owned();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && depth < 16 => walk(root, &path, depth + 1, out),
                _ => out.push(relative),
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, 0, &mut out);
    out.sort();
    out
}

/// Run the check of one file in a child process with limits, so that a file
/// made to use all memory or time stops only the child.
fn check_in_child(app: &Path, path: &str) -> Check<Vec<u8>> {
    use std::os::unix::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = std::process::Command::new(exe);
    command
        .arg("overlay-scan")
        .arg(app)
        .arg(path)
        .stdin(std::process::Stdio::null());
    unsafe {
        command.pre_exec(|| {
            let limit = |resource, value: libc::rlim_t| {
                let rlimit = libc::rlimit {
                    rlim_cur: value,
                    rlim_max: value,
                };
                if libc::setrlimit(resource, &rlimit) == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            };
            // OpenBSD has no RLIMIT_AS; its data limit covers the heap.
            #[cfg(not(target_os = "openbsd"))]
            limit(libc::RLIMIT_AS, 1 << 30)?;
            #[cfg(target_os = "openbsd")]
            limit(libc::RLIMIT_DATA, 1 << 30)?;
            limit(libc::RLIMIT_CPU, 10)?;
            limit(libc::RLIMIT_CORE, 0)?;
            limit(libc::RLIMIT_FSIZE, 0)?;
            Ok(())
        });
    }
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() && !output.stdout.is_empty() {
        return Ok(output.stdout);
    }
    let reason = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if reason.is_empty() {
        Err("the check stopped: the file used too much memory or time".into())
    } else {
        Err(reason)
    }
}

/// The entry point of `ginrose overlay-scan <Roblox.app> <path>`: check one
/// file and write the bytes Roblox gets to standard output.
pub fn scan_child(app: &Path, path: &str) -> std::process::ExitCode {
    use std::io::Write;
    let resources = app.join("Contents/Resources");
    match check_file(&resources, &paths::asset_overlay(), path) {
        Ok(output) => {
            let mut out = std::io::stdout().lock();
            if out.write_all(&output).and_then(|()| out.flush()).is_ok() {
                std::process::ExitCode::SUCCESS
            } else {
                std::process::ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Check every file in the overlay against the client at `app` (already
/// checked by `integrity::client`), keep the accepted ones and save what was
/// found. A file already accepted for this upload, unchanged since, is not
/// checked again.
pub fn scan(app: &Path, upload: &str) -> Check<Manifest> {
    let root = paths::asset_overlay();
    let kept = paths::overlay_accepted();
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&kept).map_err(|e| e.to_string())?;
    let old = Manifest::load();
    let mut manifest = Manifest {
        upload: upload.to_string(),
        ..Manifest::default()
    };
    for path in list(&root) {
        if path.ends_with(".md") || path.ends_with(".txt") {
            // Notes that come with a mod; Roblox never gets them.
            continue;
        }
        let input = match read_overlay(&root, &path, 64 << 20) {
            Ok(bytes) => sha256_hex(&bytes),
            Err(reason) => {
                let reason = format_at(&path).err().unwrap_or(reason);
                manifest.refused.insert(path, reason);
                continue;
            }
        };
        if let Some(entry) = old.accepted.get(&path)
            && old.upload == upload
            && format_at(&path).is_ok()
            && entry.output.len() == 64
            && entry.output.bytes().all(|b| b.is_ascii_hexdigit())
            && entry.input == input
            && std::fs::read(kept.join(&entry.output)).is_ok_and(|b| sha256_hex(&b) == entry.output)
        {
            manifest.accepted.insert(path, entry.clone());
            continue;
        }
        match check_in_child(app, &path) {
            Ok(output) => {
                let hash = sha256_hex(&output);
                std::fs::write(kept.join(&hash), &output).map_err(|e| e.to_string())?;
                manifest.accepted.insert(
                    path,
                    Accepted {
                        input,
                        output: hash,
                    },
                );
            }
            Err(reason) => {
                manifest.refused.insert(path, reason);
            }
        }
    }
    // Forget kept files no entry names.
    if let Ok(entries) = std::fs::read_dir(&kept) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name != "overlay.json" && !manifest.accepted.values().any(|a| a.output == name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    manifest.save()?;
    Ok(manifest)
}

/// Scan the overlay for `build` and make the copy to run; returns the
/// `Roblox.app` to run and how many files were refused. With no accepted
/// file, that is the build's own app.
pub fn prepare(build: &crate::roblox::Build) -> Check<(PathBuf, usize)> {
    let original = build.app();
    let manifest = scan(&original, &build.upload)?;
    let refused = manifest.refused.len();
    if manifest.accepted.is_empty() {
        remove_play(build);
        return Ok((original, refused));
    }
    let play = play::play_app(&build.upload);
    build_play(&original, &play, &manifest, &paths::overlay_accepted())?;
    verify_play(&original, &play, &manifest)
        .map_err(|e| format!("the copy of Roblox with the overlay is wrong: {e}"))?;
    Ok((play, refused))
}

/// Remove the copy of `build` made for the overlay, if there is one.
pub fn remove_play(build: &crate::roblox::Build) {
    if let Some(top) = play::play_app(&build.upload).parent()
        && top.exists()
    {
        let _ = std::fs::remove_dir_all(top);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosmetic_paths_are_accepted() {
        assert_eq!(
            format_at("PlatformContent/pc/textures/sky/sky512_bk.tex"),
            Ok(Format::Dds)
        );
        assert_eq!(format_at("content/sky/moon.jpg"), Ok(Format::Jpeg));
        assert_eq!(
            format_at("content/textures/Cursors/KeyboardMouse/ArrowCursor.png"),
            Ok(Format::Png)
        );
        assert_eq!(
            format_at("content/textures/ClassImages.PNG"),
            Ok(Format::Png)
        );
        assert_eq!(
            format_at("content/fonts/Arimo-Regular.ttf"),
            Ok(Format::Font)
        );
        assert_eq!(format_at("content/sounds/oof.ogg"), Ok(Format::Ogg));
    }

    #[test]
    fn code_and_advantage_paths_are_refused() {
        for path in [
            "content/avatar/meshes/head.mesh",
            "shaders/shaders_glsl3.pack",
            "builtins.shaders",
            "ExtraContent/LuaPackages/Packages/init.lua",
            "ExtraContent/scripts/x.lua",
            "content/configs/x.json",
            "content/fonts/families/Arimo.json",
            "content/textures/particles/fire_main.dds",
            "content/textures/particles/fire.png",
            "PlatformContent/pc/textures/water/normal.dds",
            "PlatformContent/pc/terrain/materials.json",
            "content/sounds/action_footsteps_plastic.mp3",
            "content/sounds/action_jump.mp3",
            "content/sounds/impact_explosion_03.mp3",
            "content/sky/clouds.dds",
            "content/textures/noise.dds",
            "content/textures/x.lua.png/../y",
            "content/textures/../../MacOS/RobloxPlayer",
            "content/textures/./a.png",
            "content/textures//a.png",
            "content/textures/a\u{e9}.png",
        ] {
            assert!(format_at(path).is_err(), "{path} was accepted");
        }
    }

    #[test]
    fn only_plain_files_are_read() {
        let root =
            std::env::temp_dir().join(format!("ginrose-overlay-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(root.join("a/plain.png"), b"x").unwrap();
        assert_eq!(read_overlay(&root, "a/plain.png", 10).unwrap(), b"x");
        assert!(read_overlay(&root, "a/plain.png", 0).is_err());

        std::os::unix::fs::symlink(root.join("a/plain.png"), root.join("a/link.png")).unwrap();
        assert!(read_overlay(&root, "a/link.png", 10).is_err());

        std::os::unix::fs::symlink(root.join("a"), root.join("b")).unwrap();
        assert!(read_overlay(&root, "b/plain.png", 10).is_err());

        std::fs::hard_link(root.join("a/plain.png"), root.join("a/hard.png")).unwrap();
        assert!(read_overlay(&root, "a/hard.png", 10).is_err());

        let fifo = std::ffi::CString::new(root.join("a/fifo.png").to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert!(read_overlay(&root, "a/fifo.png", 10).is_err());

        std::fs::write(root.join("a/empty.png"), b"").unwrap();
        assert!(read_overlay(&root, "a/empty.png", 10).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_format_must_match_roblox_s_file() {
        let png = b"\x89PNG\r\n\x1a\n....";
        let dds = b"DDS |...";
        assert!(check_bytes(Format::Png, dds, png).is_err());
        assert!(check_bytes(Format::Dds, png, png).is_err());
        assert!(check_bytes(Format::Png, b"MZ\x90\x00", png).is_err());
    }

    #[test]
    fn new_files_are_refused() {
        let resources =
            std::env::temp_dir().join(format!("ginrose-overlay-new-{}", std::process::id()));
        let root = resources.join("overlay");
        std::fs::create_dir_all(root.join("content/textures")).unwrap();
        std::fs::write(root.join("content/textures/new.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        let e = check_file(&resources, &root, "content/textures/new.png").unwrap_err();
        assert!(e.contains("only replaces"), "{e}");
        std::fs::remove_dir_all(&resources).unwrap();
    }
}
