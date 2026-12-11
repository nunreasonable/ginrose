//! Getting a Rosemary for a machine that has none: either the official
//! AppImage from microlift/rosemary's latest release, or ginrose-rosemary,
//! Ginrose's fork (nunreasonable/ginrose-rosemary) with the fixes not in the
//! official one yet, as a plain binary. ginrose-rosemary is released with
//! Ginrose, as `rosemary-ginrose-<arch>`, so that older Ginrose versions
//! still find it. A third one, ginrose-rosemary dev, is the build of the
//! fork's `dev_production` branch, which the fork's CI puts in its
//! `dev-production` pre-release with a `SHA256SUMS` file.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::{flavor, paths, roblox};

const OFFICIAL: &str = "https://api.github.com/repos/microlift/rosemary/releases/latest";
/// ginrose-rosemary is released on its own, so a fix to it needs no launcher
/// release; each person picks the version to run.
const GINROSE: &str =
    "https://api.github.com/repos/nunreasonable/ginrose-rosemary/releases?per_page=50";
/// What the tags of ginrose-rosemary's releases start with.
const TAG_PREFIX: &str = "ginrose-";
/// This launcher's version, for the releases that need a newer one.
const LAUNCHER_VERSION: &str = include_str!("../VERSION");
/// The fork's pre-release of the `dev_production` build.
const DEV: &str =
    "https://api.github.com/repos/nunreasonable/ginrose-rosemary/releases/tags/dev-production";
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Official,
    Ginrose,
    Dev,
}

impl Source {
    /// What the download writes beside the binary.
    pub fn name(self) -> &'static str {
        match self {
            Source::Official => "official",
            Source::Ginrose => "ginrose-rosemary",
            Source::Dev => "ginrose-rosemary-dev",
        }
    }

    /// The name the launcher shows.
    pub fn label(self) -> &'static str {
        match self {
            Source::Dev => "ginrose-rosemary dev",
            other => other.name(),
        }
    }

    /// The source a name written beside the binary stands for.
    pub fn from_name(name: &str) -> Option<Source> {
        [Source::Official, Source::Ginrose, Source::Dev]
            .into_iter()
            .find(|source| source.name() == name.trim())
    }
}

/// Which Rosemary the one in Ginrose's folder is, written beside it.
fn source_file() -> PathBuf {
    paths::bundled_rosemary().with_file_name("source")
}

/// The SHA-256 of the ginrose-rosemary in Ginrose's folder, written beside it.
fn hash_file() -> PathBuf {
    paths::bundled_rosemary().with_file_name("source-sha256")
}

/// The release tag of the ginrose-rosemary in Ginrose's folder.
fn tag_file() -> PathBuf {
    paths::bundled_rosemary().with_file_name("source-tag")
}

/// Write which Rosemary was put in Ginrose's folder: a [`Source`] name, or
/// "custom". Only ginrose-rosemary and its dev build have a hash kept, and
/// only ginrose-rosemary a release tag.
pub fn set_source(name: &str) {
    let _ = std::fs::write(source_file(), name);
    let source = Source::from_name(name);
    if !matches!(source, Some(Source::Ginrose | Source::Dev)) {
        let _ = std::fs::remove_file(hash_file());
    }
    if source != Some(Source::Ginrose) {
        let _ = std::fs::remove_file(tag_file());
    }
}

/// The release tag of the ginrose-rosemary in Ginrose's folder, when it is
/// one.
pub fn installed_tag() -> Option<String> {
    let bundled = paths::bundled_rosemary();
    if !bundled.is_file() || kind_of(&bundled) != Source::Ginrose.label() {
        return None;
    }
    let tag = std::fs::read_to_string(tag_file()).ok()?;
    Some(tag.trim().to_string()).filter(|tag| !tag.is_empty())
}

/// Which Rosemary `path` is, as the launcher names it: "ginrose-rosemary",
/// "ginrose-rosemary dev", "official" or "custom". A download says which it
/// got; before Ginrose 26.1 none did, and then an AppImage is the official
/// one.
pub fn kind_of(path: &Path) -> &'static str {
    if paths::shipped_rosemary().as_deref() == Some(path) {
        return Source::Ginrose.label();
    }
    if path != paths::bundled_rosemary() {
        return "custom";
    }
    match std::fs::read_to_string(source_file()) {
        Ok(name) => Source::from_name(&name).map_or("custom", Source::label),
        Err(_) if is_appimage(path) => Source::Official.label(),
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

/// Whether `path` starts on this system. One built for another stops in the
/// loader: nothing was modified, and repairing Roblox does not help.
pub fn starts(path: &Path) -> Result<(), String> {
    let out = std::process::Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run Rosemary at {}: {e}", path.display()))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "the Rosemary at {} cannot start on this system, so it was built for another one: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    ))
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

/// A release of ginrose-rosemary.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    /// The oldest launcher that runs it, when its notes name one.
    pub needs: Option<String>,
}

impl Release {
    /// The version, as the tag has it after its prefix.
    pub fn version(&self) -> &str {
        self.tag.strip_prefix(TAG_PREFIX).unwrap_or(&self.tag)
    }

    /// Whether this launcher is new enough for it.
    pub fn runs_here(&self) -> bool {
        self.needs
            .as_deref()
            .is_none_or(|needs| !newer(needs, LAUNCHER_VERSION.trim()))
    }
}

/// Whether version `a` is newer than `b`, number by number.
fn newer(a: &str, b: &str) -> bool {
    let numbers = |v: &str| {
        v.split('.')
            .map(|n| n.parse::<u32>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    numbers(a) > numbers(b)
}

/// The asset name of ginrose-rosemary for this CPU and system.
fn ginrose_name() -> String {
    format!("rosemary-ginrose-{ARCH}{SYSTEM}")
}

/// The version in the notes' line "Needs Ginrose <version> or later."
fn needs_in(notes: &str) -> Option<String> {
    notes.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Needs Ginrose ")?;
        rest.split_whitespace().next().map(str::to_string)
    })
}

/// The published releases in `answer` with a build for this system, newest
/// first, each with what GitHub says of it.
fn releases_in(answer: &Value) -> Vec<(Release, &Value)> {
    let name = ginrose_name();
    let mut found: Vec<(Release, &Value)> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|release| {
            let published = !release["draft"].as_bool().unwrap_or(false)
                && !release["prerelease"].as_bool().unwrap_or(false);
            let tag = release["tag_name"].as_str()?;
            let versioned = tag
                .strip_prefix(TAG_PREFIX)
                .is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()));
            let built = asset_url(release, |asset| asset == name).is_some();
            (published && versioned && built).then(|| {
                let needs = needs_in(release["body"].as_str().unwrap_or(""));
                let tag = tag.to_string();
                (Release { tag, needs }, release)
            })
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| {
        if newer(a.version(), b.version()) {
            std::cmp::Ordering::Less
        } else if newer(b.version(), a.version()) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    found
}

/// What GitHub's API answers at `url`.
fn github_json(url: &str) -> Result<Value, String> {
    roblox::download_agent()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("could not reach GitHub: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())
}

/// ginrose-rosemary's releases with a build for this system, newest first.
pub fn releases() -> Result<Vec<Release>, String> {
    let answer = github_json(GINROSE)?;
    Ok(releases_in(&answer).into_iter().map(|(r, _)| r).collect())
}

/// The newer ginrose-rosemary to offer, when the one `config` runs is a
/// download that follows the newest release. It asks GitHub, so it is for a
/// thread.
pub fn update(config: &Config) -> Option<Release> {
    if !config.rosemary_version.is_empty() {
        return None;
    }
    let path = config.rosemary_path()?;
    if path != paths::bundled_rosemary() || kind_of(&path) != Source::Ginrose.label() {
        return None;
    }
    let newest = releases().ok()?.into_iter().find(Release::runs_here)?;
    (installed_tag().as_deref() != Some(newest.tag.as_str())).then_some(newest)
}

/// The first asset of `release` whose name `wanted` accepts.
fn asset_url(release: &Value, wanted: impl Fn(&str) -> bool) -> Option<String> {
    release["assets"]
        .as_array()?
        .iter()
        .find(|asset| asset["name"].as_str().is_some_and(&wanted))
        .and_then(|asset| asset["browser_download_url"].as_str())
        .map(str::to_string)
}

/// The hash `SHA256SUMS` gives to the file `name`.
fn sums_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
    })
}

/// Whether the dev build in the folder is the one the release has now.
fn is_current(kept: Option<&str>, remote: &str) -> bool {
    kept.is_some_and(|kept| kept.trim().eq_ignore_ascii_case(remote))
}

/// `Ok` with the Rosemary's path, and whether it was already the current one
/// (ginrose-rosemary is only downloaded again when its hash changed).
/// `version` is the ginrose-rosemary release to get, by tag; none gets the
/// newest one this launcher runs.
pub fn download(
    source: Source,
    version: Option<&str>,
    progress: roblox::Progress,
) -> Result<(PathBuf, bool), String> {
    // ginrose-rosemary is a plain binary, not an AppImage.
    let ginrose_name = ginrose_name();
    let (api, wanted, what) = match source {
        Source::Official => (OFFICIAL, format!("-{ARCH}.AppImage"), "Rosemary"),
        Source::Ginrose => (GINROSE, ginrose_name.clone(), "ginrose-rosemary"),
        Source::Dev => (DEV, ginrose_name.clone(), "ginrose-rosemary dev"),
    };
    let agent = roblox::download_agent();
    progress(&format!("Looking up {what}"), None);
    let answer = github_json(api)?;
    let release = match source {
        Source::Official | Source::Dev => &answer,
        Source::Ginrose => {
            let releases = releases_in(&answer);
            let chosen = match version {
                Some(tag) => releases.into_iter().find(|(r, _)| r.tag == tag),
                None => releases.into_iter().find(|(r, _)| r.runs_here()),
            };
            match (chosen, version) {
                (Some((_, release)), _) => release,
                (None, Some(tag)) => {
                    return Err(format!(
                        "{tag} has no {ARCH}{SYSTEM_NAME} build, or is no longer released"
                    ));
                }
                (None, None) => {
                    return Err(format!(
                        "found no {what} for {ARCH}{SYSTEM_NAME} that this {} runs; update it",
                        flavor::current().name()
                    ));
                }
            }
        }
    };
    let tag = release["tag_name"].as_str().unwrap_or("latest").to_string();
    let url = match source {
        Source::Official => asset_url(release, |name| name.ends_with(&wanted)),
        _ => asset_url(release, |name| name == ginrose_name),
    }
    .ok_or(match source {
        Source::Dev => format!("{what} is not available for {ARCH}{SYSTEM_NAME} yet"),
        _ => format!("the latest {what} release has no {ARCH}{SYSTEM_NAME} build"),
    })?;
    let target = paths::bundled_rosemary();
    let mut expected = None;
    if source != Source::Official {
        let sums_url = asset_url(release, |name| name == "SHA256SUMS")
            .ok_or(format!("{what} {tag} has no SHA256SUMS"))?;
        let sums = agent
            .get(&sums_url)
            .call()
            .map_err(|e| format!("could not download SHA256SUMS: {e}"))?
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let hash = sums_hash(&sums, &ginrose_name)
            .ok_or_else(|| format!("SHA256SUMS has no line for {ginrose_name}"))?;
        let kept = std::fs::read_to_string(hash_file()).ok();
        if target.is_file()
            && kind_of(&target) == source.label()
            && is_current(kept.as_deref(), &hash)
        {
            if source == Source::Ginrose {
                let _ = std::fs::write(tag_file(), &tag);
            }
            return Ok((target, true));
        }
        expected = Some(hash);
    }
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
    let mut hasher = Sha256::new();
    loop {
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buffer[..n]);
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
    let actual = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if expected.as_ref().is_some_and(|hash| *hash != actual) {
        let _ = std::fs::remove_file(&partial);
        return Err(format!("the {what} download does not match its SHA256SUMS"));
    }
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::rename(&partial, &target).map_err(|e| e.to_string())?;
    set_source(source.name());
    if source != Source::Official {
        let _ = std::fs::write(hash_file(), &actual);
    }
    if source == Source::Ginrose {
        let _ = std::fs::write(tag_file(), &tag);
    }
    Ok((target, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_published_releases_built_for_this_system_newest_first() {
        let built = serde_json::json!([{ "name": ginrose_name(), "browser_download_url": "u" }]);
        let release = |tag: &str, draft: bool, prerelease: bool, assets: &Value| {
            serde_json::json!({ "tag_name": tag, "draft": draft, "prerelease": prerelease,
                "assets": assets, "body": "Needs Ginrose 99.0.0.0 or later." })
        };
        let none = serde_json::json!([]);
        let answer = serde_json::json!([
            release("ginrose-26.1.2.0", true, false, &built),
            release("ginrose-26.1.1.10", false, false, &built),
            release("dev-production", false, true, &built),
            release("ginrose-26.1.3.0", false, false, &none),
            release("ginrose-26.1.1.9", false, false, &built),
            release("v26.1.1.1", false, false, &built),
        ]);
        let tags: Vec<String> = releases_in(&answer)
            .into_iter()
            .map(|(r, _)| r.tag)
            .collect();
        assert_eq!(tags, ["ginrose-26.1.1.10", "ginrose-26.1.1.9"]);
        assert!(releases_in(&serde_json::json!([])).is_empty());
    }

    #[test]
    fn a_release_that_needs_a_newer_launcher_does_not_run_here() {
        let needing = |needs: Option<&str>| Release {
            tag: "ginrose-26.1.2.0".into(),
            needs: needs.map(str::to_string),
        };
        assert!(needing(None).runs_here());
        assert!(needing(Some(LAUNCHER_VERSION.trim())).runs_here());
        assert!(needing(Some("26.0.0.0")).runs_here());
        assert!(!needing(Some("99.0.0.0")).runs_here());
        assert_eq!(needing(None).version(), "26.1.2.0");
        assert_eq!(
            needs_in("Fixes.\n\nNeeds Ginrose 26.1.3.0 or later.\n").as_deref(),
            Some("26.1.3.0")
        );
        assert_eq!(needs_in("Fixes."), None);
        assert!(newer("26.1.10.0", "26.1.9.0"));
        assert!(!newer("26.1.9.0", "26.1.9.0"));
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

    #[test]
    fn a_source_name_round_trips() {
        for source in [Source::Official, Source::Ginrose, Source::Dev] {
            assert_eq!(Source::from_name(source.name()), Some(source));
            assert_eq!(
                Source::from_name(&format!("{}\n", source.name())),
                Some(source)
            );
        }
        assert_eq!(Source::from_name("custom"), None);
        assert_eq!(Source::Dev.name(), "ginrose-rosemary-dev");
        assert_eq!(Source::Dev.label(), "ginrose-rosemary dev");
        assert_eq!(Source::Ginrose.label(), "ginrose-rosemary");
    }

    #[test]
    fn the_asset_is_the_one_for_this_cpu_and_system() {
        let release = serde_json::json!({ "assets": [
            { "name": "rosemary-ginrose-x86_64", "browser_download_url": "https://x/a" },
            { "name": "rosemary-ginrose-x86_64-freebsd", "browser_download_url": "https://x/f" },
            { "name": "SHA256SUMS", "browser_download_url": "https://x/s" },
        ]});
        let exact = |wanted: &'static str| move |name: &str| name == wanted;
        assert_eq!(
            asset_url(&release, exact("rosemary-ginrose-x86_64")).as_deref(),
            Some("https://x/a")
        );
        assert_eq!(
            asset_url(&release, exact("rosemary-ginrose-x86_64-freebsd")).as_deref(),
            Some("https://x/f")
        );
        assert_eq!(asset_url(&release, exact("rosemary-ginrose-aarch64")), None);
        assert_eq!(
            asset_url(&release, exact("SHA256SUMS")).as_deref(),
            Some("https://x/s")
        );
        assert_eq!(asset_url(&serde_json::json!({}), exact("SHA256SUMS")), None);
    }

    #[test]
    fn the_sums_file_gives_the_hash_and_says_if_it_is_current() {
        let sums = "ABC123  rosemary-ginrose-x86_64\nfff000 *rosemary-ginrose-aarch64\n";
        assert_eq!(
            sums_hash(sums, "rosemary-ginrose-x86_64").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            sums_hash(sums, "rosemary-ginrose-aarch64").as_deref(),
            Some("fff000")
        );
        assert_eq!(sums_hash(sums, "rosemary-ginrose-x86_64-freebsd"), None);
        assert!(is_current(Some("abc123\n"), "abc123"));
        assert!(!is_current(Some("abc124"), "abc123"));
        assert!(!is_current(None, "abc123"));
    }
}
