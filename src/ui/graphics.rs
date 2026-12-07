//! The Graphics tab: the GPU, frames, and what makes them faster.

use adw::prelude::*;

use super::{QUALITIES, Shared, combo_row, group, rosemary_switch, save, switch_row};
use crate::gpu;

/// The frame pacing choices: the name, whether VSync is on, and Rosemary's
/// presentation mode.
const PACING: [(&str, bool, &str); 3] = [
    ("No tearing", false, "mailbox"),
    ("Lowest latency", false, "immediate"),
    ("VSync", true, "fifo"),
];

/// Which of [`PACING`] the settings are closest to.
fn pacing_index(vsync: bool, presentation: &str) -> u32 {
    match (vsync, presentation) {
        (true, _) => 2,
        (false, "immediate") => 1,
        _ => 0,
    }
}

/// The GPU to draw with: "Automatic", then each one on this machine. A saved
/// GPU that is not there now stays listed, so it is not lost. `set` gets the
/// id chosen, empty for "Automatic".
pub fn gpu_row(saved: &str, set: impl Fn(&str) + 'static) -> adw::ComboRow {
    let gpus = gpu::list();
    let mut items = vec!["Automatic".to_string()];
    let mut ids = vec![String::new()];
    for gpu in &gpus {
        let twins = gpus.iter().filter(|g| g.name == gpu.name).count();
        items.push(match twins {
            1 => gpu.name.clone(),
            _ => format!("{} ({})", gpu.name, gpu.pci),
        });
        ids.push(gpu.id.clone());
    }
    if !ids.iter().any(|id| id == saved) {
        items.push(format!("{saved} (not found)"));
        ids.push(saved.to_string());
    }
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    let selected = ids.iter().position(|id| id == saved).unwrap_or(0) as u32;
    combo_row(
        "GPU",
        "Automatic lets Rosemary choose, a dedicated GPU first",
        &items,
        selected,
        move |i| set(&ids[i as usize]),
    )
}

/// [`gpu_row`] for a window's settings, saved as soon as it changes.
pub fn gpu_setting(config: &Shared) -> adw::ComboRow {
    let saved = config.borrow().gpu.clone();
    let config = config.clone();
    gpu_row(&saved, move |id| {
        let mut c = config.borrow_mut();
        c.gpu = id.to_string();
        c.nvidia_only = false;
        drop(c);
        save(&config);
    })
}

pub fn page(config: &Shared) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    let c = config.borrow().clone();

    let display = adw::PreferencesGroup::new();
    display.add(&gpu_setting(config));
    let cap = adw::SpinRow::with_range(0.0, 9999.0, 1.0);
    cap.set_title("Frame cap");
    cap.set_subtitle("9999 is uncapped; 0 keeps Roblox's own setting");
    cap.set_value(f64::from(c.frame_cap));
    {
        let config = config.clone();
        cap.connect_value_notify(move |row| {
            config.borrow_mut().frame_cap = row.value() as u32;
            save(&config);
        });
    }
    display.add(&cap);
    let shared = config.clone();
    display.add(&combo_row(
        "Graphics quality",
        "Set before every launch",
        QUALITIES,
        u32::from(c.quality),
        move |i| {
            shared.borrow_mut().quality = i as u8;
            save(&shared);
        },
    ));
    let shared = config.clone();
    display.add(&combo_row(
        "Frame pacing",
        "No tearing is smooth; lowest latency may tear; VSync caps frames to the monitor",
        &PACING.map(|(name, _, _)| name),
        pacing_index(c.vsync, &c.presentation),
        move |i| {
            let (_, vsync, presentation) = PACING[i as usize];
            let mut c = shared.borrow_mut();
            c.vsync = vsync;
            c.presentation = presentation.to_string();
            drop(c);
            save(&shared);
        },
    ));
    page.add(&display);

    let performance = group("Performance", "");
    let shared = config.clone();
    performance.add(&switch_row(
        "GameMode",
        "Registers Roblox with GameMode while it runs",
        c.gamemode,
        move |on| {
            shared.borrow_mut().gamemode = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    performance.add(&switch_row(
        "MangoHud",
        "Show the MangoHud overlay",
        c.mangohud,
        move |on| {
            shared.borrow_mut().mangohud = on;
            save(&shared);
        },
    ));
    performance.add(&rosemary_switch(config, 0));
    performance.add(&rosemary_switch(config, 4));
    page.add(&performance);
    page.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_pacing_reads_the_old_settings() {
        assert_eq!(pacing_index(false, "mailbox"), 0);
        assert_eq!(pacing_index(false, ""), 0);
        assert_eq!(pacing_index(false, "immediate"), 1);
        assert_eq!(pacing_index(true, "mailbox"), 2);
        for (i, (_, vsync, presentation)) in PACING.iter().enumerate() {
            assert_eq!(pacing_index(*vsync, presentation), i as u32);
        }
    }
}
