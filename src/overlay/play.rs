//! The copy of Roblox a launch with an overlay runs: hard links to every
//! file of the checked client, with the accepted files and the flags file as
//! files of their own. It is made again on each launch, then checked.

use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::{Check, Manifest, sha256_hex};
use crate::integrity::SETTINGS_FILE;
use crate::paths;

/// Where the copy of `Roblox.app` from `upload` goes.
pub fn play_app(upload: &str) -> PathBuf {
    paths::versions_dir().join(upload).join("play/Roblox.app")
}

enum Entry {
    Dir,
    File(std::fs::Metadata),
    Link(PathBuf),
}

/// Every entry under `root`, by path relative to it.
fn entries(root: &Path) -> Check<BTreeMap<String, Entry>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Entry>) -> Check {
        for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if meta.is_dir() {
                out.insert(relative, Entry::Dir);
                walk(root, &path, out)?;
            } else if meta.file_type().is_symlink() {
                let target = std::fs::read_link(&path).map_err(|e| e.to_string())?;
                out.insert(relative, Entry::Link(target));
            } else if meta.is_file() {
                out.insert(relative, Entry::File(meta));
            } else {
                return Err(format!("{relative} is not a file"));
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}

/// The accepted file for `relative` (a path under `Roblox.app`), if any.
fn accepted<'m>(manifest: &'m Manifest, relative: &str) -> Option<&'m super::Accepted> {
    manifest
        .accepted
        .get(relative.strip_prefix("Contents/Resources/")?)
}

/// Make the copy of `original` at `play` with the manifest's files in it.
pub fn build_play(original: &Path, play: &Path, manifest: &Manifest) -> Check {
    let top = play.parent().ok_or("bad copy path")?;
    if top.exists() {
        std::fs::remove_dir_all(top).map_err(|e| format!("could not remove the old copy: {e}"))?;
    }
    std::fs::create_dir_all(play).map_err(|e| e.to_string())?;
    let kept = paths::overlay_accepted();
    let settings = format!("Contents/{SETTINGS_FILE}");
    for (relative, entry) in entries(original)? {
        let from = original.join(&relative);
        let to = play.join(&relative);
        let done = match entry {
            Entry::Dir => std::fs::create_dir(&to),
            Entry::Link(target) => std::os::unix::fs::symlink(target, &to),
            Entry::File(_) => match accepted(manifest, &relative) {
                Some(file) => std::fs::copy(kept.join(&file.output), &to).map(drop),
                None if relative == settings => std::fs::copy(&from, &to).map(drop),
                None => std::fs::hard_link(&from, &to),
            },
        };
        done.map_err(|e| format!("could not copy {relative}: {e}"))?;
    }
    Ok(())
}

/// Check the copy: the same entries as `original`, each file the same file
/// (one inode) as the original's, except the accepted files, which must
/// match the manifest, and the flags file, which must match the original's.
pub fn verify_play(original: &Path, play: &Path, manifest: &Manifest) -> Check {
    let theirs = entries(original)?;
    let ours = entries(play)?;
    if let Some(extra) = ours.keys().find(|k| !theirs.contains_key(*k)) {
        return Err(format!("the copy has a file Roblox does not: {extra}"));
    }
    if let Some(missing) = theirs.keys().find(|k| !ours.contains_key(*k)) {
        return Err(format!("the copy lacks {missing}"));
    }
    let settings = format!("Contents/{SETTINGS_FILE}");
    let mut used = 0;
    for (relative, entry) in &ours {
        let same = match (entry, &theirs[relative]) {
            (Entry::Dir, Entry::Dir) => true,
            (Entry::Link(a), Entry::Link(b)) => a == b,
            (Entry::File(meta), Entry::File(original_meta)) => {
                if let Some(file) = accepted(manifest, relative) {
                    used += 1;
                    let bytes = std::fs::read(play.join(relative)).map_err(|e| e.to_string())?;
                    meta.nlink() == 1 && sha256_hex(&bytes) == file.output
                } else if *relative == settings {
                    let a = std::fs::read(play.join(relative)).map_err(|e| e.to_string())?;
                    let b = std::fs::read(original.join(relative)).map_err(|e| e.to_string())?;
                    meta.nlink() == 1 && a == b
                } else {
                    (meta.dev(), meta.ino()) == (original_meta.dev(), original_meta.ino())
                }
            }
            _ => false,
        };
        if !same {
            return Err(format!("the copy's {relative} is not the checked file"));
        }
    }
    if used != manifest.accepted.len() {
        return Err("the copy lacks an accepted overlay file".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_is_checked() {
        let dir = std::env::temp_dir().join(format!("ginrose-overlay-play-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let original = dir.join("Roblox.app");
        let resources = original.join("Contents/Resources/content/sky");
        std::fs::create_dir_all(&resources).unwrap();
        std::fs::create_dir_all(original.join("Contents/MacOS/ClientSettings")).unwrap();
        std::fs::write(resources.join("moon.jpg"), b"moon").unwrap();
        std::fs::write(resources.join("sun.jpg"), b"sun").unwrap();
        std::fs::write(original.join(format!("Contents/{SETTINGS_FILE}")), b"{}").unwrap();
        std::os::unix::fs::symlink("sun.jpg", resources.join("star.jpg")).unwrap();

        // The accepted files live in the real data folder; use a manifest
        // whose file is put there for the test and removed after.
        let kept = paths::overlay_accepted();
        std::fs::create_dir_all(&kept).unwrap();
        let output = sha256_hex(b"new moon");
        let kept_file = kept.join(&output);
        std::fs::write(&kept_file, b"new moon").unwrap();
        let mut manifest = Manifest::default();
        manifest.accepted.insert(
            "content/sky/moon.jpg".into(),
            super::super::Accepted {
                input: "x".into(),
                output: output.clone(),
            },
        );

        let play = dir.join("play/Roblox.app");
        build_play(&original, &play, &manifest).unwrap();
        verify_play(&original, &play, &manifest).unwrap();
        assert_eq!(
            std::fs::read(play.join("Contents/Resources/content/sky/moon.jpg")).unwrap(),
            b"new moon"
        );

        // An extra file.
        std::fs::write(play.join("Contents/Resources/content/sky/extra.png"), b"x").unwrap();
        assert!(verify_play(&original, &play, &manifest).is_err());
        build_play(&original, &play, &manifest).unwrap();

        // An accepted file changed after the scan.
        std::fs::write(
            play.join("Contents/Resources/content/sky/moon.jpg"),
            b"evil",
        )
        .unwrap();
        assert!(verify_play(&original, &play, &manifest).is_err());
        build_play(&original, &play, &manifest).unwrap();

        // A file that is no longer the original's.
        let sun = play.join("Contents/Resources/content/sky/sun.jpg");
        std::fs::remove_file(&sun).unwrap();
        std::fs::write(&sun, b"sun").unwrap();
        assert!(verify_play(&original, &play, &manifest).is_err());

        std::fs::remove_file(kept_file).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
