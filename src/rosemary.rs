//! Getting a Rosemary for a machine that has none: either the official
//! AppImage from microlift/rosemary's latest release, or a build of
//! ginrose-rosemary, Ginrose's fork (nunreasonable/ginrose-rosemary) with the
//! fixes not in the official one yet, as a plain binary
//! `rosemary-ginrose-<arch>` beside a `SHA256SUMS` file. The fork releases
//! three channels, each with its own tags and numbers:
//! - `ginrose-AA.X.Y.Z`: the releases.
//! - `nikkhea-AA.X.Y.Z`: Nikkhea, pre-releases of the `dev_production` branch.
//! - `arthemis-AA.X.Y.Z`: Arthemis, pre-releases of the `dev_unstable` branch,
//!   which only Ginrose Arthemis offers.
//!
//! Ginrose 26.1.4.0 and older follow `dev_production` through the rolling
//! `dev-production` pre-release instead, which the fork still updates.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::{flavor, paths, roblox};

const OFFICIAL: &str = "https://api.github.com/repos/microlift/rosemary/releases/latest";
/// ginrose-rosemary is released on its own, so a fix to it needs no launcher
/// release; each person picks the version to run. All three channels are in
/// this one list.
const RELEASES: &str =
    "https://api.github.com/repos/nunreasonable/ginrose-rosemary/releases?per_page=100";
/// This launcher's version, for the releases that need a newer one.
const LAUNCHER_VERSION: &str = include_str!("../VERSION");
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
    /// The releases of ginrose-rosemary.
    Ginrose,
    /// Nikkhea, the `dev_production` builds.
    Dev,
    /// Arthemis, the `dev_unstable` builds.
    Arthemis,
}

impl Source {
    /// What the download writes beside the binary.
    pub fn name(self) -> &'static str {
        match self {
            Source::Official => "official",
            Source::Ginrose => "ginrose-rosemary",
            Source::Dev => "ginrose-rosemary-dev",
            Source::Arthemis => "ginrose-rosemary-arthemis",
        }
    }

    /// The name the launcher shows.
    pub fn label(self) -> &'static str {
        match self {
            Source::Dev => "Nikkhea",
            Source::Arthemis => "Arthemis",
            other => other.name(),
        }
    }

    /// The source a name written beside the binary stands for.
    pub fn from_name(name: &str) -> Option<Source> {
        [
            Source::Official,
            Source::Ginrose,
            Source::Dev,
            Source::Arthemis,
        ]
        .into_iter()
        .find(|source| source.name() == name.trim())
    }

    /// What the tags of this source's releases start with. The official
    /// Rosemary is only ever its latest release.
    fn tag_prefix(self) -> Option<&'static str> {
        match self {
            Source::Official => None,
            Source::Ginrose => Some("ginrose-"),
            Source::Dev => Some("nikkhea-"),
            Source::Arthemis => Some("arthemis-"),
        }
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
/// "custom". Only the builds of ginrose-rosemary have a hash and a release tag
/// kept.
pub fn set_source(name: &str) {
    let _ = std::fs::write(source_file(), name);
    if Source::from_name(name)
        .and_then(Source::tag_prefix)
        .is_none()
    {
        let _ = std::fs::remove_file(hash_file());
        let _ = std::fs::remove_file(tag_file());
    }
}

/// Which build of ginrose-rosemary is in Ginrose's folder, when one is.
fn installed_source() -> Option<Source> {
    let bundled = paths::bundled_rosemary();
    let name = std::fs::read_to_string(source_file()).ok()?;
    let source = Source::from_name(&name)?;
    (bundled.is_file() && source.tag_prefix().is_some()).then_some(source)
}

/// The release tag of the ginrose-rosemary build in Ginrose's folder, when it
/// is one. Builds of Nikkhea from before its tags have none.
pub fn installed_tag() -> Option<String> {
    installed_source()?;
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
        self.tag
            .split_once('-')
            .map_or(&self.tag, |(_, version)| version)
    }

    /// Whether this launcher is new enough for it.
    pub fn runs_here(&self) -> bool {
        self.needs
            .as_deref()
            .is_none_or(|needs| !newer(needs, LAUNCHER_VERSION.trim()))
    }
}

/// Whether version `a` is newer than `b`, number by number.
pub fn newer(a: &str, b: &str) -> bool {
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

/// The published releases of `source` in `answer` with a build for this
/// system, newest first, each with what GitHub says of it. Nikkhea and
/// Arthemis are pre-releases; a release of ginrose-rosemary is not.
fn releases_in(answer: &Value, source: Source) -> Vec<(Release, &Value)> {
    let name = ginrose_name();
    let Some(prefix) = source.tag_prefix() else {
        return Vec::new();
    };
    let mut found: Vec<(Release, &Value)> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|release| {
            let published = !release["draft"].as_bool().unwrap_or(false)
                && (source != Source::Ginrose || !release["prerelease"].as_bool().unwrap_or(false));
            let tag = release["tag_name"].as_str()?;
            let versioned = tag
                .strip_prefix(prefix)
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
pub fn github_json(url: &str) -> Result<Value, String> {
    roblox::download_agent()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("could not reach GitHub: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())
}

/// The releases of `source` with a build for this system, newest first.
pub fn releases(source: Source) -> Result<Vec<Release>, String> {
    let answer = github_json(RELEASES)?;
    Ok(releases_in(&answer, source)
        .into_iter()
        .map(|(r, _)| r)
        .collect())
}

/// The newer build to offer, with its channel, when the one `config` runs is
/// a download of ginrose-rosemary that follows its channel's newest. It asks
/// GitHub, so it is for a thread.
pub fn update(config: &Config) -> Option<(Source, Release)> {
    let path = config.rosemary_path()?;
    let source = installed_source()?;
    if path != paths::bundled_rosemary()
        || (source == Source::Ginrose && !config.rosemary_version.is_empty())
    {
        return None;
    }
    let newest = releases(source)
        .ok()?
        .into_iter()
        .find(Release::runs_here)?;
    (installed_tag().as_deref() != Some(newest.tag.as_str())).then_some((source, newest))
}

/// The first asset of `release` whose name `wanted` accepts.
pub fn asset_url(release: &Value, wanted: impl Fn(&str) -> bool) -> Option<String> {
    release["assets"]
        .as_array()?
        .iter()
        .find(|asset| asset["name"].as_str().is_some_and(&wanted))
        .and_then(|asset| asset["browser_download_url"].as_str())
        .map(str::to_string)
}

/// The hash `SHA256SUMS` gives to the file `name`.
pub fn sums_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
    })
}

/// The text file at `url`, for a release's `SHA256SUMS`.
pub fn text_at(url: &str) -> Result<String, String> {
    roblox::download_agent()
        .get(url)
        .call()
        .map_err(|e| format!("could not download SHA256SUMS: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

/// Download `url`, named `what` in text, to `file` and return its SHA-256.
/// The file is gone again when it is not whole or not the `expected` one.
pub fn fetch(
    url: &str,
    file: &Path,
    what: &str,
    expected: Option<&str>,
    progress: roblox::Progress,
) -> Result<String, String> {
    let mut response = roblox::download_agent()
        .get(url)
        .call()
        .map_err(|e| format!("could not download {what}: {e}"))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
    let mut out = std::fs::File::create(file).map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; 1 << 16];
    let mut done = 0u64;
    let mut hasher = Sha256::new();
    loop {
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buffer[..n]);
        done += n as u64;
        progress(
            &format!("Downloading {what} ({} MB)", done >> 20),
            total.map(|t| done as f64 / t as f64),
        );
    }
    if total.is_some_and(|t| t != done) {
        let _ = std::fs::remove_file(file);
        return Err(format!("the {what} download stopped early"));
    }
    let actual = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if expected.is_some_and(|hash| hash != actual) {
        let _ = std::fs::remove_file(file);
        return Err(format!("the {what} download does not match its SHA256SUMS"));
    }
    Ok(actual)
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
        Source::Ginrose => (RELEASES, ginrose_name.clone(), "ginrose-rosemary"),
        Source::Dev => (RELEASES, ginrose_name.clone(), "Nikkhea"),
        Source::Arthemis => (RELEASES, ginrose_name.clone(), "Arthemis"),
    };
    progress(&format!("Looking up {what}"), None);
    let answer = github_json(api)?;
    let release = match source {
        Source::Official => &answer,
        _ => {
            let releases = releases_in(&answer, source);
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
    .ok_or(format!(
        "the latest {what} release has no {ARCH}{SYSTEM_NAME} build"
    ))?;
    let target = paths::bundled_rosemary();
    let mut expected = None;
    if source != Source::Official {
        let sums_url = asset_url(release, |name| name == "SHA256SUMS")
            .ok_or(format!("{what} {tag} has no SHA256SUMS"))?;
        let sums = text_at(&sums_url)?;
        let hash = sums_hash(&sums, &ginrose_name)
            .ok_or_else(|| format!("SHA256SUMS has no line for {ginrose_name}"))?;
        let kept = std::fs::read_to_string(hash_file()).ok();
        if target.is_file()
            && kind_of(&target) == source.label()
            && is_current(kept.as_deref(), &hash)
        {
            let _ = std::fs::write(tag_file(), &tag);
            return Ok((target, true));
        }
        expected = Some(hash);
    }
    std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
    let partial = target.with_extension("part");
    let actual = fetch(
        &url,
        &partial,
        &format!("{what} {tag}"),
        expected.as_deref(),
        progress,
    )?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::rename(&partial, &target).map_err(|e| e.to_string())?;
    set_source(source.name());
    if source != Source::Official {
        let _ = std::fs::write(hash_file(), &actual);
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
        let tags: Vec<String> = releases_in(&answer, Source::Ginrose)
            .into_iter()
            .map(|(r, _)| r.tag)
            .collect();
        assert_eq!(tags, ["ginrose-26.1.1.10", "ginrose-26.1.1.9"]);
        assert!(releases_in(&serde_json::json!([]), Source::Ginrose).is_empty());
    }

    #[test]
    fn each_channel_lists_only_its_own_tags() {
        let built = serde_json::json!([{ "name": ginrose_name(), "browser_download_url": "u" }]);
        let release = |tag: &str, prerelease: bool| {
            serde_json::json!({ "tag_name": tag, "draft": false, "prerelease": prerelease,
                "assets": built, "body": "" })
        };
        let answer = serde_json::json!([
            release("arthemis-26.0.0.1", true),
            release("nikkhea-26.0.0.0", true),
            release("ginrose-26.1.4.1", false),
            release("dev-production", true),
            release("arthemis-26.0.0.0", true),
        ]);
        let tags = |source| -> Vec<String> {
            releases_in(&answer, source)
                .into_iter()
                .map(|(r, _)| r.tag)
                .collect()
        };
        assert_eq!(
            tags(Source::Arthemis),
            ["arthemis-26.0.0.1", "arthemis-26.0.0.0"]
        );
        assert_eq!(tags(Source::Dev), ["nikkhea-26.0.0.0"]);
        assert_eq!(tags(Source::Ginrose), ["ginrose-26.1.4.1"]);
        assert!(tags(Source::Official).is_empty());
        let nikkhea = Release {
            tag: "nikkhea-26.0.0.0".into(),
            needs: None,
        };
        assert_eq!(nikkhea.version(), "26.0.0.0");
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
        for source in [
            Source::Official,
            Source::Ginrose,
            Source::Dev,
            Source::Arthemis,
        ] {
            assert_eq!(Source::from_name(source.name()), Some(source));
            assert_eq!(
                Source::from_name(&format!("{}\n", source.name())),
                Some(source)
            );
        }
        assert_eq!(Source::from_name("custom"), None);
        assert_eq!(Source::Dev.name(), "ginrose-rosemary-dev");
        assert_eq!(Source::Dev.label(), "Nikkhea");
        assert_eq!(Source::Arthemis.name(), "ginrose-rosemary-arthemis");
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
