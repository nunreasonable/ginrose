//! Getting a Rosemary for a machine that has none: either the official
//! AppImage from microlift/rosemary's latest release, or ginrose-rosemary,
//! Ginrose's fork (nunreasonable/ginrose-rosemary) with the fixes not in the
//! official one yet, as a plain binary. ginrose-rosemary is released with
//! Ginrose, as `rosemary-ginrose-<arch>`, so that older Ginrose versions
//! still find it.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::Value;

use crate::config::Config;
use crate::{flavor, paths, roblox};

const OFFICIAL: &str = "https://api.github.com/repos/microlift/rosemary/releases/latest";
/// Ginrose and Ginrose Studio are released from this one repository, each under
/// its own tags, and the list comes newest first.
const GINROSE: &str = "https://api.github.com/repos/nunreasonable/ginrose/releases?per_page=50";
/// This machine's CPU as release assets name it: `x86_64` or `aarch64`.
const ARCH: &str = std::env::consts::ARCH;
/// What the name of ginrose-rosemary for this system ends in, after the CPU.
#[cfg(not(target_os = "freebsd"))]
const SYSTEM: &str = "";
#[cfg(target_os = "freebsd")]
const SYSTEM: &str = "-freebsd";
/// This system as the message about a missing build names it, after the CPU.
#[cfg(not(target_os = "freebsd"))]
const SYSTEM_NAME: &str = "";
#[cfg(target_os = "freebsd")]
const SYSTEM_NAME: &str = " FreeBSD";

#[derive(Clone, Copy, PartialEq)]
pub enum Source {
    Official,
    Ginrose,
}

impl Source {
    /// The name the launcher shows, and the download writes beside the
    /// binary.
    pub fn name(self) -> &'static str {
        match self {
            Source::Official => "official",
            Source::Ginrose => "ginrose-rosemary",
        }
    }
}

/// Which Rosemary the one in Ginrose's folder is, written beside it.
fn source_file() -> PathBuf {
    paths::bundled_rosemary().with_file_name("source")
}

/// Write which Rosemary was put in Ginrose's folder: a [`Source`] name, or
/// "custom".
pub fn set_source(name: &str) {
    let _ = std::fs::write(source_file(), name);
}

/// Which Rosemary `path` is: "ginrose-rosemary", "official" or "custom". A
/// download says which it got; before Ginrose 26.1 none did, and then an
/// AppImage is the official one.
pub fn kind_of(path: &Path) -> &'static str {
    if path == Path::new(paths::FLATPAK_ROSEMARY) {
        return Source::Ginrose.name();
    }
    if path != paths::bundled_rosemary() {
        return "custom";
    }
    match std::fs::read_to_string(source_file()) {
        Ok(name) if name.trim() == Source::Ginrose.name() => Source::Ginrose.name(),
        Ok(name) if name.trim() == Source::Official.name() => Source::Official.name(),
        Ok(_) => "custom",
        Err(_) if is_appimage(path) => Source::Official.name(),
        Err(_) => "custom",
    }
}

/// Which Rosemary `config` runs Roblox with; none when there is none.
pub fn kind(config: &Config) -> Option<&'static str> {
    config.rosemary_path().map(|path| kind_of(&path))
}

/// A type 2 AppImage has `AI` and 2 after the ELF header's first eight bytes.
fn is_appimage(path: &Path) -> bool {
    let mut head = [0u8; 11];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .is_ok_and(|()| &head[8..] == b"AI\x02")
}

/// What `rosemary --version` says, on one line: "rosemary 0.5.0 (18586f03)".
/// An AppImage takes a moment to start, so this is for a thread; one that
/// does not answer in ten seconds is stopped.
pub fn version(path: &Path) -> Option<String> {
    let mut child = std::process::Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while child.try_wait().ok()?.is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let mut text = String::new();
    child.stdout.take()?.read_to_string(&mut text).ok()?;
    version_line(&text)
}

fn version_line(text: &str) -> Option<String> {
    let first = text.lines().next()?.trim();
    let commit = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("commit:"))
        .map(str::trim);
    match commit {
        Some(commit) if !first.is_empty() => Some(format!("{first} ({commit})")),
        _ => (!first.is_empty()).then(|| first.to_string()),
    }
}

/// The tags this launcher's releases have: vAA.X.Y.Z for Ginrose,
/// studio-vAA.X.Y.Z for Ginrose Studio.
fn tag_prefix() -> &'static str {
    if flavor::is_studio() { "studio-v" } else { "v" }
}

/// The newest published release in `releases` whose tag is `prefix` and a
/// version.
fn latest_of<'a>(releases: &'a Value, prefix: &str) -> Option<&'a Value> {
    releases.as_array()?.iter().find(|release| {
        let published = !release["draft"].as_bool().unwrap_or(false)
            && !release["prerelease"].as_bool().unwrap_or(false);
        let tag = release["tag_name"].as_str().unwrap_or("");
        published
            && tag
                .strip_prefix(prefix)
                .is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()))
    })
}

pub fn download(source: Source, progress: roblox::Progress) -> Result<PathBuf, String> {
    // ginrose-rosemary is a plain binary, not an AppImage.
    let (api, wanted, what) = match source {
        Source::Official => (OFFICIAL, format!("-{ARCH}.AppImage"), "Rosemary"),
        Source::Ginrose => (
            GINROSE,
            format!("rosemary-ginrose-{ARCH}{SYSTEM}"),
            "ginrose-rosemary",
        ),
    };
    let agent = roblox::download_agent();
    progress(&format!("Looking up the latest {what}"), None);
    let answer: Value = agent
        .get(api)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("could not reach GitHub: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    let release = match source {
        Source::Official => &answer,
        // The Rosemary a launcher's own latest release came with.
        Source::Ginrose => latest_of(&answer, tag_prefix())
            .ok_or(format!("found no {} release", flavor::current().name()))?,
    };
    let tag = release["tag_name"].as_str().unwrap_or("latest").to_string();
    let url = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|asset| asset["browser_download_url"].as_str())
        .find(|url| url.ends_with(&wanted))
        .ok_or(format!(
            "the latest {what} release has no {ARCH}{SYSTEM_NAME} build"
        ))?
        .to_string();
    let target = paths::bundled_rosemary();
    std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
    let partial = target.with_extension("part");
    let mut response = agent
        .get(&url)
        .call()
        .map_err(|e| format!("could not download {what}: {e}"))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
    let mut file = std::fs::File::create(&partial).map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        progress(
            &format!("Downloading {what} {tag} ({} MB)", done >> 20),
            total.map(|t| done as f64 / t as f64),
        );
    }
    if total.is_some_and(|t| t != done) {
        let _ = std::fs::remove_file(&partial);
        return Err(format!("the {what} download stopped early"));
    }
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::rename(&partial, &target).map_err(|e| e.to_string())?;
    set_source(source.name());
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_newest_published_release_of_its_own_kind() {
        let releases = serde_json::json!([
            { "tag_name": "studio-v26.0.7.0", "draft": true, "prerelease": false },
            { "tag_name": "v26.0.7.0", "draft": false, "prerelease": true },
            { "tag_name": "studio-v26.0.6.0", "draft": false, "prerelease": false },
            { "tag_name": "dev-production", "draft": false, "prerelease": false },
            { "tag_name": "v26.0.5.1", "draft": false, "prerelease": false },
        ]);
        let tag = |prefix| latest_of(&releases, prefix).map(|r| r["tag_name"].as_str().unwrap());
        assert_eq!(tag("v"), Some("v26.0.5.1"));
        assert_eq!(tag("studio-v"), Some("studio-v26.0.6.0"));
        assert_eq!(latest_of(&serde_json::json!([]), "v"), None);
    }

    #[test]
    fn the_version_fits_on_one_line() {
        let text = "rosemary 0.5.0\ncommit: 18586f03\nbuilt:  2026-12-07\n";
        assert_eq!(
            version_line(text).as_deref(),
            Some("rosemary 0.5.0 (18586f03)")
        );
        assert_eq!(
            version_line("rosemary 0.4.2\n").as_deref(),
            Some("rosemary 0.4.2")
        );
        assert_eq!(version_line(""), None);
    }
}
