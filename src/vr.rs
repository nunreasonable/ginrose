//! Roblox on a big screen in a VR headset, with the scene's depth, which
//! Rosemary makes through the system's OpenXR loader and runtime. It is not
//! Roblox's own VR: games do not see the headset.

use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::Config;
use crate::upscaler;

/// How wide the screen can be, in metres. It is 3 m away.
pub const WIDTHS: [u32; 4] = [2, 3, 4, 6];
pub const DEFAULT_WIDTH: u32 = 3;

/// How deep the picture can be, in percent of what a person's eyes would see.
pub const DEPTHS: [(u32, &str); 4] = [(0, "Flat"), (50, "Low"), (100, "Natural"), (150, "Strong")];
pub const DEFAULT_DEPTH: u32 = 100;

/// What Rosemary opens (`xr.rs` there).
const LOADERS: [&CStr; 2] = [c"libopenxr_loader.so.1", c"libopenxr_loader.so"];

/// Whether the OpenXR loader is installed, found as Rosemary finds it.
pub fn loader() -> bool {
    LOADERS.iter().any(|name| {
        // SAFETY: a NUL-terminated name; the loader does nothing when opened,
        // and is closed at once.
        unsafe {
            let library = libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
            !library.is_null() && libc::dlclose(library) == 0
        }
    })
}

/// Where the loader reads which runtime to use, first to last.
fn runtime_manifests() -> Vec<PathBuf> {
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(path) = set("XR_RUNTIME_JSON") {
        return vec![path.into()];
    }
    let own = set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(set("HOME")?).join(".config")));
    let system = set("XDG_CONFIG_DIRS").unwrap_or("/etc/xdg".into());
    own.into_iter()
        .chain(std::env::split_paths(&system))
        .chain(["/etc".into()])
        .map(|dir| dir.join("openxr/1/active_runtime.json"))
        .collect()
}

/// A runtime's name, or its library's: never a path, which can hold the
/// user's name.
fn runtime_name(manifest: &str) -> Option<String> {
    let manifest: serde_json::Value = serde_json::from_str(manifest).ok()?;
    let runtime = &manifest["runtime"];
    if let Some(name) = runtime["name"].as_str() {
        return Some(name.to_string());
    }
    let library = Path::new(runtime["library_path"].as_str()?);
    Some(library.file_name()?.to_string_lossy().into_owned())
}

/// The report's line.
pub fn describe() -> String {
    let runtime = runtime_manifests()
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .map(|text| runtime_name(&text).unwrap_or("unreadable".into()));
    format!(
        "loader {}, runtime {}",
        if loader() { "installed" } else { "not found" },
        runtime.as_deref().unwrap_or("not set")
    )
}

pub fn environment(config: &Config, command: &mut Command) {
    if !config.vr_screen {
        return;
    }
    command.env("ROSEMARY_VR_SCREEN", config.vr_width.to_string());
    let strength = f64::from(config.vr_depth) / 100.0;
    command.env("ROSEMARY_VR_DEPTH", strength.to_string());
    command.env("ROSEMARY_DLSSG_CAMERA", upscaler::ROBLOX_CAMERA);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_is_asked_for_only_when_on() {
        let mut config = Config::default();
        let mut command = Command::new("true");
        environment(&config, &mut command);
        assert_eq!(command.get_envs().count(), 0);
        config.vr_screen = true;
        config.vr_depth = 50;
        environment(&config, &mut command);
        let given: Vec<_> = command
            .get_envs()
            .filter_map(|(name, value)| Some((name.to_str()?, value?.to_str()?)))
            .collect();
        assert!(given.contains(&("ROSEMARY_VR_SCREEN", "3")));
        assert!(given.contains(&("ROSEMARY_VR_DEPTH", "0.5")));
        assert!(given.contains(&("ROSEMARY_DLSSG_CAMERA", upscaler::ROBLOX_CAMERA)));
    }

    #[test]
    fn the_defaults_can_be_picked() {
        assert!(WIDTHS.contains(&DEFAULT_WIDTH));
        assert!(DEPTHS.iter().any(|&(depth, _)| depth == DEFAULT_DEPTH));
    }

    #[test]
    fn a_runtime_is_named_without_its_folder() {
        let library = r#"{"runtime": {"library_path": "/home/someone/lib/libopenxr_wivrn.so"}}"#;
        assert_eq!(runtime_name(library).as_deref(), Some("libopenxr_wivrn.so"));
        let named = r#"{"runtime": {"name": "Monado", "library_path": "x.so"}}"#;
        assert_eq!(runtime_name(named).as_deref(), Some("Monado"));
        assert_eq!(runtime_name("{}"), None);
        assert_eq!(runtime_name("no"), None);
    }
}
