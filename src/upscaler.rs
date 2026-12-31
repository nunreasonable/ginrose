//! What cleans up the scene Roblox draws, enlarges one drawn smaller for more
//! FPS, and makes frames between those Roblox draws: AMD FSR, which is part of
//! Rosemary and runs on any GPU, or NVIDIA DLSS, which the player downloads
//! (`dlss`).

use std::path::PathBuf;
use std::process::Command;

use crate::config::Config;
use crate::{dlss, paths};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Upscaler {
    Off,
    Fsr,
    Dlss,
}

impl Upscaler {
    pub fn label(self) -> &'static str {
        match self {
            Upscaler::Off => "Off",
            Upscaler::Fsr => "AMD FSR 3.1",
            Upscaler::Dlss => "NVIDIA DLSS",
        }
    }

    /// What MangoHud calls its line.
    pub fn short(self) -> &'static str {
        match self {
            Upscaler::Off => "Upscaler",
            Upscaler::Fsr => "FSR",
            Upscaler::Dlss => "DLSS",
        }
    }
}

/// The one the player picked.
pub fn picked(config: &Config) -> Upscaler {
    match (config.dlss_picture, config.fsr_picture) {
        (true, _) => Upscaler::Dlss,
        (_, true) => Upscaler::Fsr,
        _ => Upscaler::Off,
    }
}

pub fn pick(config: &mut Config, upscaler: Upscaler) {
    config.dlss_picture = upscaler == Upscaler::Dlss;
    config.fsr_picture = upscaler == Upscaler::Fsr;
}

/// The one this launch uses.
pub fn active(config: &Config) -> Upscaler {
    match picked(config) {
        Upscaler::Dlss if !dlss::picture_ready(config) => Upscaler::Off,
        picked => picked,
    }
}

/// What of these makes frames on this launch. FSR's are first: they can be
/// turned on where DLSS cannot, over a setting left on for another card.
pub fn frames(config: &Config) -> Upscaler {
    match config.fsr_frame_generation {
        true => Upscaler::Fsr,
        false if dlss::active(config) => Upscaler::Dlss,
        false => Upscaler::Off,
    }
}

/// What makes frames between those Roblox draws: one of these, or the NVIDIA
/// driver itself (`smooth_motion`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Generator {
    Off,
    Fsr,
    Dlss,
    SmoothMotion,
}

impl Generator {
    pub fn label(self) -> &'static str {
        match self {
            Generator::Off => "Off",
            Generator::Fsr => "AMD FSR",
            Generator::Dlss => "NVIDIA DLSS",
            Generator::SmoothMotion => "NVIDIA Smooth Motion",
        }
    }
}

/// The one the player picked, in the order a launch tries them: settings from
/// before there was one choice may have several on.
pub fn generator(config: &Config, dlss_installed: bool) -> Generator {
    if config.fsr_frame_generation {
        Generator::Fsr
    } else if config.dlss_frame_generation && dlss_installed {
        Generator::Dlss
    } else if config.smooth_motion {
        Generator::SmoothMotion
    } else {
        Generator::Off
    }
}

pub fn pick_generator(config: &mut Config, generator: Generator) {
    config.fsr_frame_generation = generator == Generator::Fsr;
    config.dlss_frame_generation = generator == Generator::Dlss;
    config.smooth_motion = generator == Generator::SmoothMotion;
}

/// How the scene is drawn, by the names AMD and NVIDIA share.
pub struct Mode {
    /// What Rosemary and the config call it.
    pub id: &'static str,
    pub label: &'static str,
}

/// From the best picture to the most FPS; the first is the default.
pub const MODES: [Mode; 4] = [
    Mode {
        id: "native",
        label: "Native / DLAA (100%)",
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
pub fn mode(config: &Config) -> usize {
    MODES
        .iter()
        .position(|mode| mode.id == config.dlss_mode)
        .unwrap_or(0)
}

/// Where Roblox keeps each frame's camera: `Globals.ViewProjection`, a
/// world-to-clip float4x4 stored by rows at the start of vertex buffer 0.
pub const ROBLOX_CAMERA: &str = "vertex:0:0:rows";

/// Where Roblox keeps the share of its scene textures it draws on, which
/// water and glass read the scene behind them by: a float2 in the same
/// constants, bound at the same index for vertices and fragments.
const ROBLOX_FRACTION: &str = "0:808";

/// Where Rosemary writes what it does, such as "2x, 98 real/s, 97 made/s,
/// FSR Quality", while it does any; there is no file otherwise.
pub fn status() -> PathBuf {
    paths::runtime_dir().join(format!(
        "{}-dlssg-status",
        crate::flavor::current().command()
    ))
}

/// MangoHud's line: the upscaler of this launch, and its mode while Rosemary
/// says that it works; "off" otherwise, as in Roblox's menus.
pub fn mangohud_lines(config: &Config) -> [String; 2] {
    let upscaler = active(config);
    let check = match upscaler {
        Upscaler::Off => "echo off".into(),
        // No commas or double quotes, which MangoHud's config may split on.
        _ => format!(
            "grep -oE 'DLAA|Native|Quality|Balanced|Performance' '{}' 2>/dev/null || echo off",
            status().display()
        ),
    };
    [
        format!("custom_text={}", upscaler.short()),
        format!("exec={check}"),
    ]
}

/// Tell Rosemary what cleans up the scene, whether FSR makes frames, and
/// what all of it needs to know of Roblox.
pub fn environment(config: &Config, command: &mut Command) {
    let variable = match active(config) {
        Upscaler::Off => None,
        Upscaler::Fsr => Some("ROSEMARY_FSR_PICTURE"),
        Upscaler::Dlss => Some("ROSEMARY_DLSS_PICTURE"),
    };
    let maker = frames(config);
    if variable.is_none() && maker == Upscaler::Off {
        return;
    }
    if maker == Upscaler::Fsr {
        command.env("ROSEMARY_FSR_FRAMES", "2");
    }
    if let Some(variable) = variable {
        command.env(variable, MODES[mode(config)].id);
        command.env("ROSEMARY_DLSS_FRACTION", ROBLOX_FRACTION);
    }
    command.env("ROSEMARY_DLSSG_CAMERA", ROBLOX_CAMERA);
    // A file left by an earlier run would claim frames this one did not make.
    let _ = std::fs::remove_file(status());
    command.env("ROSEMARY_DLSSG_STATUS", status());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_mode_is_the_first() {
        let mut config = Config::default();
        assert_eq!(mode(&config), 0);
        config.dlss_mode = "performance".into();
        assert_eq!(MODES[mode(&config)].id, "performance");
        config.dlss_mode = "ultra".into();
        assert_eq!(mode(&config), 0);
    }

    #[test]
    fn only_one_is_picked() {
        let mut config = Config::default();
        assert_eq!(picked(&config), Upscaler::Off);
        for upscaler in [Upscaler::Dlss, Upscaler::Fsr, Upscaler::Off] {
            pick(&mut config, upscaler);
            assert_eq!(picked(&config), upscaler);
            assert!(!(config.dlss_picture && config.fsr_picture));
        }
    }

    #[test]
    fn only_one_makes_frames() {
        use Generator::*;
        let mut config = Config::default();
        assert_eq!(generator(&config, true), Off);
        for picked in [Dlss, SmoothMotion, Fsr, Off] {
            pick_generator(&mut config, picked);
            assert_eq!(generator(&config, true), picked);
        }
    }

    #[test]
    fn several_generators_left_on_show_the_one_that_runs() {
        let mut config = Config {
            smooth_motion: true,
            dlss_frame_generation: true,
            ..Config::default()
        };
        assert_eq!(generator(&config, false), Generator::SmoothMotion);
        assert_eq!(generator(&config, true), Generator::Dlss);
        config.fsr_frame_generation = true;
        assert_eq!(generator(&config, true), Generator::Fsr);
    }

    #[test]
    fn mangohud_names_the_upscaler() {
        let mut config = Config::default();
        assert_eq!(
            mangohud_lines(&config),
            ["custom_text=Upscaler", "exec=echo off"]
        );
        pick(&mut config, Upscaler::Fsr);
        let [name, check] = mangohud_lines(&config);
        assert_eq!(name, "custom_text=FSR");
        assert!(check.contains("Quality") && !check.contains([',', '"']));
    }

    #[test]
    fn fsr_makes_frames_alone() {
        let mut config = Config::default();
        assert_eq!(frames(&config), Upscaler::Off);
        config.fsr_frame_generation = true;
        config.dlss_frame_generation = true;
        assert_eq!(frames(&config), Upscaler::Fsr);
        assert!(!dlss::active(&config));
        let mut command = Command::new("true");
        environment(&config, &mut command);
        let given: Vec<_> = command.get_envs().map(|(name, _)| name).collect();
        assert!(given.contains(&"ROSEMARY_FSR_FRAMES".as_ref()));
        assert!(given.contains(&"ROSEMARY_DLSSG_CAMERA".as_ref()));
        assert!(!given.contains(&"ROSEMARY_FSR_PICTURE".as_ref()));
    }

    #[test]
    fn fsr_needs_nothing_installed() {
        let mut config = Config::default();
        pick(&mut config, Upscaler::Fsr);
        config.dlss_mode = "quality".into();
        let mut command = Command::new("true");
        environment(&config, &mut command);
        let value = |name: &str| {
            command
                .get_envs()
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value?.to_str().map(String::from))
        };
        assert_eq!(value("ROSEMARY_FSR_PICTURE").as_deref(), Some("quality"));
        assert_eq!(
            value("ROSEMARY_DLSSG_CAMERA").as_deref(),
            Some(ROBLOX_CAMERA)
        );
        assert_eq!(value("ROSEMARY_DLSS_PICTURE"), None);
        assert_eq!(value("ROSEMARY_DLSSG_LIBRARY"), None);
    }
}
