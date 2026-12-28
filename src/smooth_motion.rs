//! NVIDIA Smooth Motion: the NVIDIA driver's own frame generation for any
//! Vulkan program, in its `VK_LAYER_NV_present` layer. Nothing is
//! downloaded: drivers new enough have it.

use std::process::Command;

use crate::config::Config;
use crate::gpu;
use crate::upscaler::{self, Upscaler};

const LAYER: &str = "VK_LAYER_NV_present";

/// Whether the driver has the layer, and a card runs NVIDIA's driver.
pub fn available() -> bool {
    gpu::list().iter().any(|g| g.driver == "nvidia")
        && gpu::vulkan_dirs("implicit_layer.d").iter().any(|dir| {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .any(|entry| {
                    std::fs::read_to_string(entry.path()).is_ok_and(|text| text.contains(LAYER))
                })
        })
}

/// The command MangoHud runs for the line that says whether the layer is in
/// Roblox: only a layer actually loaded into the process counts.
pub const MANGOHUD_CHECK: &str =
    "grep -q libnvidia-present /proc/$PPID/maps && echo 2x || echo off";

pub fn environment(config: &Config, command: &mut Command) {
    // Two frame generators would each double the other's frames.
    if !config.smooth_motion || upscaler::frames(config) != Upscaler::Off {
        return;
    }
    command.env("NVPRESENT_ENABLE_SMOOTH_MOTION", "1");
    // By default the layer presents from a compute queue of its own; Roblox
    // froze on its first frames that way.
    command.env("NVPRESENT_QUEUE_FAMILY", "1");
}
