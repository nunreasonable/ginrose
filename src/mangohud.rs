//! MangoHud, laid out by Ginrose: the frame rate, which frame generation is
//! on, and the CPU and GPU by name. A `MANGOHUD_CONFIG` or
//! `MANGOHUD_CONFIGFILE` in Ginrose's custom variables wins over it; the
//! user's own MangoHud config stays for their other games.

use std::process::Command;

use crate::config::Config;
use crate::{dlss, gpu, paths, smooth_motion};

pub fn environment(config: &Config, command: &mut Command) {
    if !config.mangohud {
        return;
    }
    command.env("MANGOHUD", "1");
    let path = paths::cache_dir().join("mangohud.conf");
    let written = std::fs::create_dir_all(paths::cache_dir())
        .and_then(|_| std::fs::write(&path, layout(config, &cpu_name(), gpu::in_use(&config.gpu))));
    if written.is_ok() {
        command.env("MANGOHUD_CONFIGFILE", path);
    }
}

fn layout(config: &Config, cpu: &str, gpu: Option<gpu::Gpu>) -> String {
    let mut lines = vec![
        "legacy_layout=0",
        "table_columns=3",
        "font_size=20",
        "font_size_text=20",
        "no_small_font",
        "round_corners=8",
        "background_alpha=0.6",
        "text_outline",
        "fps_text=Roblox",
        "fps",
        "frametime",
        "present_mode",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    let dlss = dlss::active(config);
    let smooth_motion = config.smooth_motion && !dlss;
    if smooth_motion {
        lines.push("custom_text=Smooth Motion".into());
        lines.push(format!("exec={}", smooth_motion::MANGOHUD_CHECK));
    }
    if dlss::picture_active(config) {
        lines.push("custom_text=DLSS".into());
        lines.push(format!("exec={}", dlss::mangohud_checks().picture));
    }
    if dlss {
        let checks = dlss::mangohud_checks();
        lines.push("custom_text=DLSS-G".into());
        lines.push(format!("exec={}", checks.mode));
        lines.push("custom_text=Frames".into());
        lines.push(format!("exec={}", checks.real));
        lines.push(format!("exec={}", checks.made));
    }
    if !smooth_motion && !dlss {
        lines.push("custom_text=Frame gen".into());
        lines.push("exec=echo off".into());
    }
    if !cpu.is_empty() {
        lines.push(format!("cpu_text={cpu}"));
    }
    lines.extend(["cpu_stats", "cpu_temp"].map(String::from));
    if let Some(gpu) = gpu {
        lines.push(format!("pci_dev={}", gpu.pci));
        lines.push(format!("gpu_text={}", short_gpu(&gpu.name)));
    }
    lines.extend(["gpu_stats", "gpu_temp", "vram", "frame_timing"].map(String::from));
    lines.join("\n") + "\n"
}

/// The CPU's model, without its maker's marks and clock: "i5-12600K".
fn cpu_name() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("model name")?
                    .split_once(':')
                    .map(|(_, v)| short_cpu(v))
            })
        })
        .unwrap_or_default()
}

fn short_cpu(model: &str) -> String {
    let model = model.split(" @ ").next().unwrap_or(model);
    let model = model
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(tm)", "");
    model
        .split_whitespace()
        .filter(|word| {
            !matches!(
                *word,
                "Intel" | "AMD" | "Core" | "CPU" | "Processor" | "Gen"
            ) && !word.ends_with("-Core")
                && !is_ordinal(word)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "12th", as in "12th Gen".
fn is_ordinal(word: &str) -> bool {
    ["st", "nd", "rd", "th"].iter().any(|end| {
        word.strip_suffix(end)
            .is_some_and(|n| n.parse::<u32>().is_ok())
    })
}

/// "NVIDIA GeForce RTX 5060 Ti" as "RTX 5060 Ti".
fn short_gpu(name: &str) -> String {
    name.split_whitespace()
        .filter(|word| !matches!(*word, "NVIDIA" | "GeForce" | "AMD" | "Intel"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_cpu_models() {
        assert_eq!(
            short_cpu(" 12th Gen Intel(R) Core(TM) i5-12600K"),
            "i5-12600K"
        );
        assert_eq!(
            short_cpu("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz"),
            "i7-8700K"
        );
        assert_eq!(
            short_cpu("AMD Ryzen 7 5800X 8-Core Processor"),
            "Ryzen 7 5800X"
        );
        assert_eq!(short_cpu("Intel(R) Core(TM) Ultra 7 155H"), "Ultra 7 155H");
    }

    #[test]
    fn shortens_gpu_names() {
        assert_eq!(short_gpu("NVIDIA GeForce RTX 5060 Ti"), "RTX 5060 Ti");
        assert_eq!(short_gpu("AMD Radeon RX 7600"), "Radeon RX 7600");
    }

    #[test]
    fn says_frame_generation_is_off_when_nothing_makes_frames() {
        let text = layout(&Config::default(), "i5-12600K", None);
        assert!(text.contains("custom_text=Frame gen\nexec=echo off\n"));
        assert!(text.contains("cpu_text=i5-12600K\n"));
        assert!(!text.contains("pci_dev="));
    }
}
