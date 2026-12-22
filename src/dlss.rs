//! NVIDIA DLSS, which Ginrose never ships: Frame Generation, and the DLSS
//! that cleans up the scene at its own size (DLAA) or enlarges one drawn
//! smaller. When a player turns one on and accepts NVIDIA's license, Ginrose
//! downloads NVIDIA's files from NVIDIA's own repository, at one fixed
//! release, checks each is exactly the file NVIDIA published there, and
//! builds Ginrose's bridge (`bridge/`) against NVIDIA's NGX SDK with the
//! player's own C++ compiler. Rosemary loads that bridge; it never contains
//! anything of NVIDIA's.
//!
//! Files are checked by their git blob id, the SHA-1 of `blob <size>\0` and
//! the bytes, which the repository itself names each file by.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha1::{Digest, Sha1};

use crate::{gpu, paths, roblox};

/// The NVIDIA/DLSS commit of release v310.9.16.
const COMMIT: &str = "9981c6350dc58c0ce21f024fd65e31e851c31689";

/// A file of the release, as the repository names it.
struct Pinned {
    path: &'static str,
    size: u64,
    blob: &'static str,
}

impl Pinned {
    fn name(&self) -> &'static str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }
}

const LICENSE: Pinned = Pinned {
    path: "LICENSE.txt",
    size: 26_620,
    blob: "80756566d773cdac55179c5ae16c4495df7f73b5",
};

#[cfg(target_arch = "x86_64")]
const LIBRARY: Pinned = Pinned {
    path: "lib/Linux_x86_64/rel/libnvidia-ngx-dlssg.so.310.9.16",
    size: 7_391_232,
    blob: "8b0fd6f4787f8b753133a3dd5eac32c9cd324b64",
};

#[cfg(target_arch = "aarch64")]
const LIBRARY: Pinned = Pinned {
    path: "lib/Linux_aarch64/rel/libnvidia-ngx-dlssg.so.310.9.16",
    size: 7_260_112,
    blob: "b9e6ada87b3dcd85f9a5214320fd791d80101da1",
};

/// The library that cleans up the scene.
#[cfg(target_arch = "x86_64")]
const PICTURE_LIBRARY: Pinned = Pinned {
    path: "lib/Linux_x86_64/rel/libnvidia-ngx-dlss.so.310.9.16",
    size: 59_481_944,
    blob: "c0d8c62499ba768b125243a975dd8bc861d46dee",
};

#[cfg(target_arch = "aarch64")]
const PICTURE_LIBRARY: Pinned = Pinned {
    path: "lib/Linux_aarch64/rel/libnvidia-ngx-dlss.so.310.9.16",
    size: 59_336_544,
    blob: "989298aa0ba47c8b3a129944fd695bc9c3241ee7",
};

/// NVIDIA's libraries, which stay installed next to the bridge.
const LIBRARIES: [Pinned; 2] = [LIBRARY, PICTURE_LIBRARY];

/// The NGX SDK's loader, which the bridge is linked with.
#[cfg(target_arch = "x86_64")]
const LOADER: Pinned = Pinned {
    path: "lib/Linux_x86_64/libnvsdk_ngx.a",
    size: 89_002,
    blob: "814048ff314e060365422c0686dd428cd40e2eff",
};

#[cfg(target_arch = "aarch64")]
const LOADER: Pinned = Pinned {
    path: "lib/Linux_aarch64/libnvsdk_ngx.a",
    size: 84_938,
    blob: "e973bf32747ac202b2647fcf7763815de86b509f",
};

/// The NGX headers the bridge includes, and nothing more.
const HEADERS: [Pinned; 9] = [
    Pinned {
        path: "include/nvsdk_ngx.h",
        size: 40_289,
        blob: "ae6b49174049eed69cc377b2fffd3c901651f764",
    },
    Pinned {
        path: "include/nvsdk_ngx_defs.h",
        size: 44_313,
        blob: "807fa2475e90214f6846b9b4840be92e7bd66b5b",
    },
    Pinned {
        path: "include/nvsdk_ngx_defs_dlssg.h",
        size: 23_208,
        blob: "367a3a05c952e6de062797490979fd4616de83e2",
    },
    Pinned {
        path: "include/nvsdk_ngx_defs_vk.h",
        size: 3_196,
        blob: "f02503e1ce90e5320053ca10883883ae71100136",
    },
    Pinned {
        path: "include/nvsdk_ngx_helpers_dlssg_vk.h",
        size: 17_077,
        blob: "9db4ff7de4209495adceb56ab1c759d868200418",
    },
    Pinned {
        path: "include/nvsdk_ngx_helpers_vk.h",
        size: 19_720,
        blob: "664ac5302ea62cb57cd03a3779cbe2fc0a418397",
    },
    Pinned {
        path: "include/nvsdk_ngx_params.h",
        size: 7_744,
        blob: "014d9f4adec600ea3677947b7f98258da9f9c7fc",
    },
    Pinned {
        path: "include/nvsdk_ngx_params_dlssg.h",
        size: 6_137,
        blob: "69c6715e28456380a92e658a482d243f6c96b43e",
    },
    Pinned {
        path: "include/nvsdk_ngx_vk.h",
        size: 38_382,
        blob: "70d895409132b68eff0d6027fb1ea2552d8c749b",
    },
];

/// Ginrose's own bridge sources, MIT.
const BRIDGE_SOURCES: [(&str, &str); 2] = [
    ("ginrose_dlssg.h", include_str!("../bridge/ginrose_dlssg.h")),
    ("dlssg.cpp", include_str!("../bridge/dlssg.cpp")),
];

/// C++ compilers to build the bridge with, in the order tried.
const COMPILERS: [&str; 3] = ["c++", "g++", "clang++"];

/// Whose DLSS is, for the player.
pub const NOTICE: &str =
    "NVIDIA DLSS belongs to NVIDIA. Ginrose is not affiliated with NVIDIA or endorsed by it.";

/// Why the Flatpak has none of it.
pub const NOT_IN_FLATPAK: &str = "DLSS needs a C++ compiler to build Ginrose's bridge to it, \
     which the Flatpak does not have. Install Ginrose from another package to use it";

/// The version shown to the player.
pub const VERSION: &str = "310.9.16";

fn url(file: &Pinned) -> String {
    format!(
        "https://raw.githubusercontent.com/NVIDIA/DLSS/{COMMIT}/{}",
        file.path
    )
}

fn dir() -> PathBuf {
    paths::data_dir().join("nvidia-dlss")
}

/// One of NVIDIA's libraries, under its own name; NGX looks for it next to
/// the bridge.
fn library(file: &Pinned) -> PathBuf {
    dir().join(file.name())
}

/// The bridge Rosemary loads.
pub fn bridge() -> PathBuf {
    dir().join("libginrose-dlssg.so")
}

/// Names the license accepted and the bridge sources built, so a newer
/// Ginrose with other ones asks and builds again.
fn stamp() -> PathBuf {
    dir().join("installed")
}

fn wanted_stamp() -> String {
    let mut hasher = Sha1::new();
    for (name, text) in BRIDGE_SOURCES {
        hasher.update(name);
        hasher.update(text);
    }
    format!(
        "license {}\nbridge {}\n",
        LICENSE.blob,
        hex(&hasher.finalize())
    )
}

/// Whether this machine can use it: NVIDIA's library is for Linux, and runs
/// on GeForce RTX cards with NVIDIA's own driver.
pub fn available() -> bool {
    cfg!(target_os = "linux") && gpu::list().iter().any(gpu::Gpu::runs_dlss)
}

/// The bridge, when everything is downloaded, built and its license
/// accepted. A library of another size is not this release: it is not used.
pub fn installed() -> Option<PathBuf> {
    let whole = LIBRARIES
        .iter()
        .all(|file| std::fs::metadata(library(file)).is_ok_and(|found| found.len() == file.size));
    let stamp = std::fs::read_to_string(stamp()).ok()?;
    let bridge = bridge();
    (whole && stamp == wanted_stamp() && bridge.is_file()).then_some(bridge)
}

fn blob_id(bytes_len: u64) -> Sha1 {
    let mut hasher = Sha1::new();
    hasher.update(format!("blob {bytes_len}\0"));
    hasher
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// NVIDIA's license text, as published with the release.
pub fn license() -> Result<String, String> {
    let text = roblox::agent()
        .get(&url(&LICENSE))
        .call()
        .map_err(|e| format!("could not download NVIDIA's license: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let mut hasher = blob_id(text.len() as u64);
    hasher.update(text.as_bytes());
    if hex(&hasher.finalize()) != LICENSE.blob {
        return Err("NVIDIA's license is not the text of this release".into());
    }
    Ok(text)
}

fn compiler() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    COMPILERS.iter().find_map(|name| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    })
}

/// What building the bridge needs and this machine lacks, found out before
/// the player reads a license and downloads anything.
pub fn ready() -> Result<PathBuf, String> {
    if paths::in_flatpak() {
        return Err(NOT_IN_FLATPAK.into());
    }
    let compiler =
        compiler().ok_or("building the bridge needs a C++ compiler: install g++ or clang")?;
    let mut check = Command::new(&compiler)
        .args(["-x", "c++", "-fsyntax-only", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not run {}: {e}", compiler.display()))?;
    if let Some(mut source) = check.stdin.take() {
        let _ = source.write_all(b"#include <vulkan/vulkan.h>\n");
    }
    match check.wait() {
        Ok(status) if status.success() => Ok(compiler),
        _ => Err("building the bridge needs the Vulkan headers: install vulkan-headers (libvulkan-dev on Debian and Ubuntu)".into()),
    }
}

/// Download one file into `to`, checked; `progress` gets the bytes so far.
fn fetch(file: &Pinned, to: &Path, progress: &dyn Fn(u64)) -> Result<(), String> {
    let partial = to.with_extension("part");
    let mut response = roblox::download_agent()
        .get(&url(file))
        .call()
        .map_err(|e| format!("could not download {}: {e}", file.name()))?;
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(file.size + 1)
        .reader();
    let mut out = std::fs::File::create(&partial).map_err(|e| e.to_string())?;
    let mut hasher = blob_id(file.size);
    let mut buffer = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buffer[..n]);
        done += n as u64;
        progress(done);
    }
    if done != file.size || hex(&hasher.finalize()) != file.blob {
        let _ = std::fs::remove_file(&partial);
        return Err(format!("{} is not the file NVIDIA published", file.name()));
    }
    std::fs::rename(&partial, to).map_err(|e| e.to_string())
}

/// Download NVIDIA's files and build the bridge, after the player accepted
/// the license.
pub fn install(progress: roblox::Progress) -> Result<PathBuf, String> {
    let compiler = ready()?;
    let dir = dir();
    let sdk = dir.join("sdk");
    std::fs::create_dir_all(&sdk).map_err(|e| e.to_string())?;
    let files: Vec<(&Pinned, PathBuf)> = LIBRARIES
        .iter()
        .map(|file| (file, library(file)))
        .chain(std::iter::once((&LOADER, sdk.join(LOADER.name()))))
        .chain(HEADERS.iter().map(|h| (h, sdk.join(h.name()))))
        .collect();
    let total: u64 = files.iter().map(|(f, _)| f.size).sum();
    let mut before = 0u64;
    for (file, to) in &files {
        fetch(file, to, &|done| {
            progress(
                &format!("Downloading NVIDIA DLSS {VERSION}"),
                Some((before + done) as f64 / total as f64),
            )
        })?;
        before += file.size;
    }
    progress("Building the bridge", None);
    for (name, text) in BRIDGE_SOURCES {
        std::fs::write(sdk.join(name), text).map_err(|e| e.to_string())?;
    }
    let target = bridge();
    let partial = target.with_extension("part");
    let output = Command::new(&compiler)
        .args(["-std=c++17", "-O2", "-fPIC", "-shared", "-I"])
        .arg(&sdk)
        .arg(sdk.join("dlssg.cpp"))
        .arg(sdk.join(LOADER.name()))
        .args(["-ldl", "-lpthread", "-o"])
        .arg(&partial)
        .output()
        .map_err(|e| format!("could not run {}: {e}", compiler.display()))?;
    // NVIDIA's files are in the bridge now; the copies are not kept.
    let _ = std::fs::remove_dir_all(&sdk);
    if !output.status.success() {
        let _ = std::fs::remove_file(&partial);
        let errors = String::from_utf8_lossy(&output.stderr);
        let last: Vec<&str> = errors.lines().rev().take(4).collect();
        return Err(format!(
            "the bridge did not build: {}",
            last.into_iter().rev().collect::<Vec<_>>().join(" | ")
        ));
    }
    std::fs::rename(&partial, &target).map_err(|e| e.to_string())?;
    std::fs::write(stamp(), wanted_stamp()).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Delete NVIDIA's libraries, the bridge and the license acceptance.
pub fn remove() -> Result<(), String> {
    match std::fs::remove_dir_all(dir()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Where Rosemary writes what DLSS Frame Generation does, such as "2x, 98
/// frames/s", while NVIDIA makes frames; there is no file otherwise.
fn status() -> PathBuf {
    paths::runtime_dir().join(format!(
        "{}-dlssg-status",
        crate::flavor::current().command()
    ))
}

/// What MangoHud shows of DLSS-G, from the status Rosemary writes as
/// "2x, 98 real/s, 97 made/s, DLAA": the mode, and the frames Roblox drew and the
/// frames made between them each second.
pub struct MangohudChecks {
    pub mode: String,
    pub real: String,
    pub made: String,
    /// The mode, such as "DLAA" or "Quality", while DLSS cleans up the scene.
    pub picture: String,
}

pub fn mangohud_checks() -> MangohudChecks {
    let status = status();
    let status = status.display();
    // No commas or double quotes, which MangoHud's config may split on.
    let count =
        |name: &str| format!("sed 's|.* \\([0-9]*\\) {name}.*|\\1 {name}|' '{status}' 2>/dev/null");
    MangohudChecks {
        mode: format!("sed 's|[^0-9x].*||' '{status}' 2>/dev/null || echo off"),
        real: count("real"),
        made: count("made"),
        picture: format!(
            "grep -oE 'DLAA|Quality|Balanced|Performance' '{status}' 2>/dev/null || echo off"
        ),
    }
}

/// Where Roblox keeps each frame's camera: `Globals.ViewProjection`, a
/// world-to-clip float4x4 stored by rows at the start of vertex buffer 0.
const ROBLOX_CAMERA: &str = "vertex:0:0:rows";

/// Where Roblox keeps the share of its scene textures it draws on, which
/// water and glass read the scene behind them by: a float2 in the same
/// constants, bound at the same index for vertices and fragments.
const ROBLOX_FRACTION: &str = "0:808";

/// How the scene is drawn for DLSS, by NVIDIA's names.
pub struct Mode {
    /// What Rosemary and the config call it.
    pub id: &'static str,
    pub label: &'static str,
}

/// From the best picture to the most FPS; the first is the default.
pub const MODES: [Mode; 4] = [
    Mode {
        id: "native",
        label: "DLAA (full size)",
    },
    Mode {
        id: "quality",
        label: "Quality (67%)",
    },
    Mode {
        id: "balanced",
        label: "Balanced (58%)",
    },
    Mode {
        id: "performance",
        label: "Performance (50%)",
    },
];

/// Where the mode the player picked is in `MODES`.
pub fn mode(config: &crate::config::Config) -> usize {
    MODES
        .iter()
        .position(|mode| mode.id == config.dlss_mode)
        .unwrap_or(0)
}

/// The frames shown for each one Roblox draws, which the player picks from.
pub const FRAMES: [u32; 3] = [2, 3, 4];

/// Whether this launch runs DLSS Frame Generation.
pub fn active(config: &crate::config::Config) -> bool {
    config.dlss_frame_generation
        && gpu::in_use(&config.gpu).is_some_and(|gpu| gpu.makes_frames())
        && installed().is_some()
}

/// Whether this launch cleans up the scene with DLSS.
pub fn picture_active(config: &crate::config::Config) -> bool {
    config.dlss_picture
        && gpu::in_use(&config.gpu).is_some_and(|gpu| gpu.runs_dlss())
        && installed().is_some()
}

/// Tell Rosemary where the bridge is and what to use it for, when the player
/// turned something of it on.
pub fn environment(config: &crate::config::Config, command: &mut std::process::Command) {
    // Asked for on a card that cannot do it, frame generation would keep the
    // bridge from starting, and the rest of DLSS with it.
    let (makes, cleans) = (active(config), picture_active(config));
    if (makes || cleans)
        && let Some(bridge) = installed()
    {
        command.env("ROSEMARY_DLSSG_LIBRARY", bridge);
        command.env("ROSEMARY_DLSSG_CAMERA", ROBLOX_CAMERA);
        let several = gpu::in_use(&config.gpu).is_some_and(|gpu| gpu.makes_several_frames());
        let frames = if !makes {
            1
        } else if several && FRAMES.contains(&config.dlss_frames) {
            config.dlss_frames
        } else {
            FRAMES[0]
        };
        command.env("ROSEMARY_DLSSG_FRAMES", frames.to_string());
        if cleans {
            command.env("ROSEMARY_DLSS_PICTURE", MODES[mode(config)].id);
            command.env("ROSEMARY_DLSS_FRACTION", ROBLOX_FRACTION);
        }
        let log_dir = paths::logs_dir().join("ngx");
        if std::fs::create_dir_all(&log_dir).is_ok() {
            command.env("ROSEMARY_DLSSG_LOG_DIR", log_dir);
        }
        // A file left by an earlier run would claim frames this one did not make.
        let _ = std::fs::remove_file(status());
        command.env("ROSEMARY_DLSSG_STATUS", status());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_file_by_its_git_blob_id() {
        // `git hash-object` of a file holding "hello\n".
        let mut hasher = blob_id(6);
        hasher.update(b"hello\n");
        assert_eq!(
            hex(&hasher.finalize()),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
    }

    #[test]
    fn an_unknown_mode_is_the_first() {
        let mut config = crate::config::Config::default();
        assert_eq!(mode(&config), 0);
        config.dlss_mode = "performance".into();
        assert_eq!(MODES[mode(&config)].id, "performance");
        config.dlss_mode = "ultra".into();
        assert_eq!(mode(&config), 0);
    }

    #[test]
    fn downloads_from_the_pinned_commit() {
        assert!(url(&LIBRARY).starts_with(
            "https://raw.githubusercontent.com/NVIDIA/DLSS/9981c6350dc58c0ce21f024fd65e31e851c31689/lib/Linux_"
        ));
        assert!(library(&LIBRARY).ends_with("libnvidia-ngx-dlssg.so.310.9.16"));
        assert!(library(&PICTURE_LIBRARY).ends_with("libnvidia-ngx-dlss.so.310.9.16"));
        assert!(
            HEADERS
                .iter()
                .all(|h| url(h).contains("/include/nvsdk_ngx"))
        );
    }
}
