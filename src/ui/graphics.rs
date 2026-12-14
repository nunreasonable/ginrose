//! The Graphics tab: the GPU, frames, and what makes them faster. Ginrose
//! Studio has it too, without the game's frame cap and quality.

use adw::prelude::*;

use super::{QUALITIES, Shared, combo_row, group, rosemary_switch, save, switch_row};
use crate::{flavor, gpu};

/// A frame pacing choice: the name, whether VSync is on, and Rosemary's
/// presentation mode.
type Pacing = (&'static str, bool, &'static str);

const PACING: [Pacing; 3] = [
    ("No tearing", false, "mailbox"),
    ("Lowest latency", false, "immediate"),
    ("VSync", true, "fifo"),
];

/// Studio's choices also keep Rosemary's own presentation, its default.
const STUDIO_PACING: [Pacing; 4] = [
    ("Rosemary's own", false, ""),
    PACING[0],
    PACING[1],
    PACING[2],
];

/// Which of `choices` the settings are closest to: the first is the fallback.
fn pacing_index(choices: &[Pacing], vsync: bool, presentation: &str) -> u32 {
    choices
        .iter()
        .position(|(_, on, mode)| *on == vsync && (vsync || *mode == presentation))
        .unwrap_or(0) as u32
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
    let studio = flavor::is_studio();

    let display = adw::PreferencesGroup::new();
    display.add(&gpu_setting(config));
    if !studio {
        game_frames(config, &display);
    }
    let choices: &'static [Pacing] = match studio {
        true => &STUDIO_PACING,
        false => &PACING,
    };
    let shared = config.clone();
    display.add(&combo_row(
        "Frame pacing",
        match studio {
            true => "VSync keeps an editor that stays open for hours cool; the others draw as fast as they can",
            false => "No tearing is smooth; lowest latency may tear; VSync caps frames to the monitor",
        },
        &choices.iter().map(|(name, _, _)| *name).collect::<Vec<_>>(),
        pacing_index(choices, c.vsync, &c.presentation),
        move |i| {
            let (_, vsync, presentation) = choices[i as usize];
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
        match studio {
            true => "Registers Studio with GameMode while it runs, for playtesting",
            false => "Registers Roblox with GameMode while it runs",
        },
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
    for index in [0, 5, 6, 4, 9] {
        performance.add(&rosemary_switch(config, index));
    }
    page.add(&performance);
    page.add(&hud_group(config));
    page.upcast()
}

/// The game's frame cap and graphics quality, which Studio does not use.
fn game_frames(config: &Shared, display: &adw::PreferencesGroup) {
    let c = config.borrow().clone();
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
}

/// Ginrose's own performance panel over the game, which needs ginrose-rosemary.
fn hud_group(config: &Shared) -> adw::PreferencesGroup {
    let c = config.borrow().clone();
    let group = group(
        "Performance panel",
        "Frame rate, frame times, Roblox's CPU and memory, and the GPU's load, memory and temperature over the game, with the last 30 seconds of frame rate. Works with ginrose-rosemary",
    );
    let shared = config.clone();
    group.add(&switch_row(
        "Show the performance panel",
        "Shift + F12 hides or shows it in game",
        c.perf_hud,
        move |on| {
            shared.borrow_mut().perf_hud = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    group.add(&combo_row(
        "Position",
        "",
        &crate::hud::POSITIONS.map(|(_, label)| label),
        crate::hud::position_index(&c.perf_hud_position),
        move |index| {
            shared.borrow_mut().perf_hud_position = crate::hud::position_name(index).to_string();
            save(&shared);
        },
    ));
    group
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_pacing_reads_the_old_settings() {
        assert_eq!(pacing_index(&PACING, false, "mailbox"), 0);
        assert_eq!(pacing_index(&PACING, false, ""), 0);
        assert_eq!(pacing_index(&PACING, false, "immediate"), 1);
        assert_eq!(pacing_index(&PACING, true, "mailbox"), 2);
        for choices in [&PACING[..], &STUDIO_PACING[..]] {
            for (i, (_, vsync, presentation)) in choices.iter().enumerate() {
                assert_eq!(pacing_index(choices, *vsync, presentation), i as u32);
            }
        }
    }

    #[test]
    fn studio_pacing_keeps_rosemarys_own_presentation() {
        assert_eq!(pacing_index(&STUDIO_PACING, false, ""), 0);
        assert_eq!(pacing_index(&STUDIO_PACING, false, "mailbox"), 1);
        assert_eq!(pacing_index(&STUDIO_PACING, true, ""), 3);
        // A mode no choice names falls back to the first, not a wrong one.
        assert_eq!(pacing_index(&STUDIO_PACING, false, "fifo_relaxed"), 0);
    }
}
