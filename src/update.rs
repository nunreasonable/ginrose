//! Updating the launcher itself, from its own releases. Ginrose, Ginrose
//! Studio and Ginrose Arthemis are released from one repository, each under
//! its own tags, as an archive with the program in it beside a `SHA256SUMS`.
//!
//! Only a program in the home folder that no package owns is replaced. A
//! package's program is the package manager's to update, and the Flatpak
//! cannot change itself, so for those this only says where the release is.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::flavor::{self, Flavor};
use crate::{desktop, paths, roblox, rosemary, uninstall};

const RELEASES: &str = "https://api.github.com/repos/nunreasonable/ginrose/releases?per_page=100";
const ARCH: &str = std::env::consts::ARCH;
/// What the name of an archive for this system has after the CPU.
const SYSTEM: &str = if cfg!(target_os = "freebsd") {
    "-freebsd"
} else if cfg!(target_os = "openbsd") {
    "-openbsd"
} else {
    ""
};

/// This launcher's version. Ginrose Arthemis counts its own.
pub fn version() -> &'static str {
    match flavor::current() {
        Flavor::Arthemis => include_str!("../ARTHEMIS_VERSION"),
        _ => include_str!("../VERSION"),
    }
    .trim()
}

/// What the tags of `flavor`'s releases start with.
fn tag_prefix(flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::Player => "v",
        Flavor::Studio => "studio-v",
        Flavor::Arthemis => "arthemis-",
    }
}

fn archive(flavor: Flavor, version: &str) -> String {
    let command = flavor.command();
    match flavor {
        Flavor::Arthemis => format!("{command}-{ARCH}{SYSTEM}.tar.gz"),
        _ => format!("{command}-{version}-{ARCH}{SYSTEM}.tar.gz"),
    }
}

/// A release newer than this launcher.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    /// The release's page, for a program this app cannot replace.
    pub page: String,
    /// Whether this app can put the new program in its own place.
    pub replaces: bool,
    archive: String,
    url: String,
    sums_url: String,
}

/// The newest release of `flavor` in `answer`, with an archive for this
/// system, when it is newer than `current`.
fn newer_in(answer: &Value, flavor: Flavor, current: &str) -> Option<Update> {
    let mut newest: Option<Update> = None;
    for release in answer.as_array()? {
        let Some(version) = release["tag_name"]
            .as_str()
            .and_then(|tag| tag.strip_prefix(tag_prefix(flavor)))
            .filter(|version| version.starts_with(|c: char| c.is_ascii_digit()))
        else {
            continue;
        };
        // Every release of Arthemis is a pre-release; one of the others is
        // not for everybody.
        let skipped = release["draft"].as_bool().unwrap_or(false)
            || (flavor != Flavor::Arthemis && release["prerelease"].as_bool().unwrap_or(false));
        let than = newest.as_ref().map_or(current, |u| u.version.as_str());
        if skipped || !rosemary::newer(version, than) {
            continue;
        }
        let archive = archive(flavor, version);
        let (Some(url), Some(sums_url)) = (
            rosemary::asset_url(release, |name| name == archive),
            rosemary::asset_url(release, |name| name == "SHA256SUMS"),
        ) else {
            continue;
        };
        newest = Some(Update {
            version: version.to_string(),
            page: release["html_url"].as_str().unwrap_or_default().to_string(),
            replaces: false,
            archive,
            url,
            sums_url,
        });
    }
    newest
}

/// The newest release, when it is newer than this launcher. It asks GitHub
/// and the package managers, so it is for a thread.
pub fn check() -> Result<Option<Update>, String> {
    let answer = rosemary::github_json(RELEASES)?;
    Ok(
        newer_in(&answer, flavor::current(), version()).map(|update| Update {
            replaces: replaceable(paths::program()),
            ..update
        }),
    )
}

fn replaceable(program: &Path) -> bool {
    program.starts_with(paths::home_dir()) && uninstall::package_command(program).is_none()
}

/// Download `update` and put it in this program's place. What is running
/// stays the old one until it is started again.
pub fn install(update: &Update, progress: roblox::Progress) -> Result<(), String> {
    let dir = paths::cache_dir_for(flavor::current()).join("update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let result = download(update, &dir, progress).and_then(|new| replace(&new, paths::program()));
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    // Its menu entries and icon may have changed too.
    if desktop::starts(paths::program()) {
        let _ = std::process::Command::new(paths::program())
            .arg("install-desktop")
            .stdin(Stdio::null())
            .status();
    }
    Ok(())
}

/// The new program, unpacked in `dir` and known to start here.
fn download(update: &Update, dir: &Path, progress: roblox::Progress) -> Result<PathBuf, String> {
    let name = flavor::current().name();
    let sums = rosemary::text_at(&update.sums_url)?;
    let hash = rosemary::sums_hash(&sums, &update.archive)
        .ok_or_else(|| format!("SHA256SUMS has no line for {}", update.archive))?;
    let archive = dir.join("archive.tar.gz");
    let what = format!("{name} {}", update.version);
    rosemary::fetch(&update.url, &archive, &what, Some(&hash), progress)?;
    let new = unpack(&archive, dir, flavor::current().command())?;
    // One built for another system, or not the version its release says,
    // which would be offered again after each update.
    let out = std::process::Command::new(&new)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run the new {name}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "the new {name} cannot start on this system: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let said = String::from_utf8_lossy(&out.stdout);
    match said.trim() == what {
        true => Ok(new),
        false => Err(format!("the download is {}, not {what}", said.trim())),
    }
}

/// Unpack `archive` in `dir` and find `command` in it: at its top, or in a
/// folder named after the release.
fn unpack(archive: &Path, dir: &Path, command: &str) -> Result<PathBuf, String> {
    let out = crate::process::command("tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run tar: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "could not unpack the download: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let folders = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    std::iter::once(dir.to_path_buf())
        .chain(folders.flatten().map(|entry| entry.path()))
        .map(|folder| folder.join(command))
        .find(|file| file.is_file())
        .ok_or_else(|| format!("the archive has no {command} in it"))
}

/// Put `new` in `program`'s place in one step, so there is always one there.
fn replace(new: &Path, program: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let beside = program.with_extension("new");
    std::fs::copy(new, &beside)
        .and_then(|_| {
            std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(0o755))?;
            std::fs::rename(&beside, program)
        })
        .map_err(|e| {
            let _ = std::fs::remove_file(&beside);
            format!("could not replace {}: {e}", program.display())
        })
}

static RESTART: AtomicBool = AtomicBool::new(false);

/// Start the program again once the app has quit. Studio's is one per user,
/// so the new one cannot start before that.
pub fn restart_after_quit() {
    RESTART.store(true, Ordering::Relaxed);
}

/// Become the program now in this one's place, when that was asked for.
pub fn restart_if_asked() {
    use std::os::unix::process::CommandExt;
    if RESTART.load(Ordering::Relaxed) {
        let e = std::process::Command::new(paths::program()).exec();
        eprintln!("{}: could not restart: {e}", flavor::current().command());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(flavor: Flavor, version: &str, prerelease: bool) -> Value {
        let name = archive(flavor, version);
        serde_json::json!({
            "tag_name": format!("{}{version}", tag_prefix(flavor)),
            "draft": false,
            "prerelease": prerelease,
            "html_url": "page",
            "assets": [
                { "name": name, "browser_download_url": "archive" },
                { "name": "SHA256SUMS", "browser_download_url": "sums" },
            ],
        })
    }

    #[test]
    fn each_launcher_finds_only_its_own_newest_release() {
        let answer = serde_json::json!([
            release(Flavor::Arthemis, "26.0.0.3", true),
            release(Flavor::Studio, "26.1.7.0", false),
            release(Flavor::Player, "26.1.5.9", false),
            release(Flavor::Player, "26.1.5.10", false),
            release(Flavor::Player, "27.0.0.0", true),
        ]);
        let found = |flavor, current| newer_in(&answer, flavor, current).map(|u| u.version);
        assert_eq!(
            found(Flavor::Player, "26.1.5.1").as_deref(),
            Some("26.1.5.10")
        );
        assert_eq!(
            found(Flavor::Studio, "26.1.4.0").as_deref(),
            Some("26.1.7.0")
        );
        assert_eq!(
            found(Flavor::Arthemis, "26.0.0.2").as_deref(),
            Some("26.0.0.3")
        );
        assert_eq!(found(Flavor::Player, "26.1.5.10"), None);
        assert_eq!(found(Flavor::Arthemis, "26.0.1.0"), None);
    }

    #[test]
    fn a_release_without_this_systems_archive_or_its_hashes_is_not_offered() {
        for missing in 0..2 {
            let mut one = release(Flavor::Player, "26.1.6.0", false);
            one["assets"].as_array_mut().unwrap().remove(missing);
            let answer = serde_json::json!([one]);
            assert_eq!(newer_in(&answer, Flavor::Player, "26.1.5.1"), None);
        }
    }

    /// Answer each request for `/<name>` with that file, for as long as the
    /// test runs.
    fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let request: Vec<String> = lines
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let path = request[0].split(' ').nth(1).unwrap();
                let body = &files
                    .iter()
                    .find(|(name, _)| &path[1..] == *name)
                    .unwrap()
                    .1;
                let head = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length:";
                let _ = write!(stream, "{head} {}\r\n\r\n", body.len());
                let _ = stream.write_all(body);
            }
        });
        address
    }

    #[test]
    fn only_a_whole_download_of_the_right_version_is_taken() {
        use sha2::{Digest, Sha256};
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("ginrose-download-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (case, says, hashed, wanted) in [
            ("good", "Ginrose 99.0.0.0", true, Ok(())),
            ("old", "Ginrose 1.0.0.0", true, Err("not Ginrose 99.0.0.0")),
            ("broken", "Ginrose 99.0.0.0", false, Err("does not match")),
        ] {
            let (made, dir) = (root.join(case).join("made"), root.join(case).join("out"));
            std::fs::create_dir_all(&made).unwrap();
            std::fs::create_dir_all(&dir).unwrap();
            let program = made.join("ginrose");
            std::fs::write(&program, format!("#!/bin/sh\necho {says}\n")).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            let packed = crate::process::command("tar")
                .arg("-czf")
                .arg(root.join(case).join("archive"))
                .arg("-C")
                .arg(&made)
                .arg("ginrose")
                .status()
                .unwrap();
            assert!(packed.success());
            let bytes = std::fs::read(root.join(case).join("archive")).unwrap();
            let hash = match hashed {
                true => Sha256::digest(&bytes)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>(),
                false => "0".repeat(64),
            };
            let address = serve(vec![
                ("sums", format!("{hash}  a.tar.gz\n").into_bytes()),
                ("archive", bytes),
            ]);
            let update = Update {
                version: "99.0.0.0".into(),
                page: String::new(),
                replaces: true,
                archive: "a.tar.gz".into(),
                url: format!("{address}/archive"),
                sums_url: format!("{address}/sums"),
            };
            match (download(&update, &dir, &|_, _| {}), wanted) {
                (Ok(new), Ok(())) => assert_eq!(new, dir.join("ginrose")),
                (Err(e), Err(part)) => assert!(e.contains(part), "{case}: {e}"),
                (got, _) => panic!("{case}: {got:?}"),
            }
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_program_in_an_archive_takes_the_old_ones_place() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ginrose-update-{}", std::process::id()));
        for folder in ["", "ginrose-1/"] {
            let _ = std::fs::remove_dir_all(&dir);
            let made = dir.join("made").join(folder);
            std::fs::create_dir_all(&made).unwrap();
            std::fs::create_dir_all(dir.join("out")).unwrap();
            std::fs::write(made.join("ginrose"), "new").unwrap();
            let archive = dir.join("archive.tar.gz");
            let status = crate::process::command("tar")
                .arg("-czf")
                .arg(&archive)
                .arg("-C")
                .arg(dir.join("made"))
                .arg(".")
                .status()
                .unwrap();
            assert!(status.success());
            let program = dir.join("ginrose");
            std::fs::write(&program, "old").unwrap();
            let new = unpack(&archive, &dir.join("out"), "ginrose").unwrap();
            replace(&new, &program).unwrap();
            assert_eq!(std::fs::read_to_string(&program).unwrap(), "new");
            let mode = std::fs::metadata(&program).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
            assert!(!program.with_extension("new").exists());
            assert!(unpack(&archive, &dir.join("out"), "other").is_err());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
