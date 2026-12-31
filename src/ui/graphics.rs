//! The Graphics tab: the GPU, frames, and what makes them faster. Ginrose
//! Studio has it too, without the game's frame cap and quality.

use adw::prelude::*;
use gtk::glib;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{
    QUALITIES, Shared, button_row, combo_row, group, on_thread, progress_area, rosemary_switch,
    save, switch_row,
};
use crate::config::Config;
use crate::upscaler::{self, Upscaler};
use crate::vr;
use crate::{dlss, flavor, gpu, smooth_motion};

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
        "Show the MangoHud overlay, with the frame generation in use and the CPU and GPU",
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
    if !studio && smooth_motion::available() {
        page.add(&smooth_motion_group(config));
    }
    if !studio {
        for group in upscaling_groups(config) {
            page.add(&group);
        }
        page.add(&vr_group(config));
    }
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

/// NVIDIA Smooth Motion, which the driver has: nothing to download.
fn smooth_motion_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group(
        "NVIDIA Smooth Motion",
        "The NVIDIA driver makes a frame between each two Roblox draws, for twice the frames on \
         screen. Needs a GeForce RTX 40 or newer. It adds a little input lag, and helps most \
         where Roblox draws less than half your monitor's refresh rate. FSR or DLSS frame \
         generation, when on, runs instead",
    );
    let shared = config.clone();
    group.add(&switch_row(
        "Smooth Motion",
        "MangoHud says 2x when the driver is making frames",
        config.borrow().smooth_motion,
        move |on| {
            shared.borrow_mut().smooth_motion = on;
            save(&shared);
        },
    ));
    group
}

/// Roblox on a screen in a VR headset.
fn vr_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group(
        "VR screen (experimental)",
        "Shows Roblox on a big screen in a VR headset too, with depth. It is not Roblox's own VR: \
         you play with the mouse, keyboard or controller, and games do not see the headset. Not \
         tested on a real headset yet, so please tell us how it goes",
    );
    if crate::paths::in_flatpak() {
        let row = adw::ActionRow::new();
        row.set_title("Not in the Flatpak");
        row.set_subtitle("The Flatpak has no OpenXR loader; the other packages use your system's");
        group.add(&row);
        return group;
    }
    let needs = match vr::loader() {
        true => "Start WiVRn, Monado or SteamVR before Roblox",
        false => {
            "Needs the OpenXR loader, which is not installed: libopenxr-loader1 on Debian and \
             Ubuntu, openxr-libs on Fedora, openxr on Arch"
        }
    };
    let shared = config.clone();
    group.add(&switch_row(
        "Show Roblox in the headset",
        needs,
        config.borrow().vr_screen,
        move |on| {
            shared.borrow_mut().vr_screen = on;
            save(&shared);
        },
    ));
    let labels = vr::WIDTHS.map(|width| format!("{width} m"));
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let picked = config.borrow().vr_width;
    let picked = vr::WIDTHS.iter().position(|&width| width == picked);
    let shared = config.clone();
    group.add(&combo_row(
        "Screen width",
        "The screen is 3 m away",
        &labels,
        picked.unwrap_or(1) as u32,
        move |at| {
            if let Some(&width) = vr::WIDTHS.get(at as usize) {
                shared.borrow_mut().vr_width = width;
                save(&shared);
            }
        },
    ));
    let labels = vr::DEPTHS.map(|(_, label)| label);
    let picked = config.borrow().vr_depth;
    let picked = vr::DEPTHS.iter().position(|&(depth, _)| depth == picked);
    let shared = config.clone();
    group.add(&combo_row(
        "Depth",
        "Pick a lower one if your eyes get tired",
        &labels,
        picked.unwrap_or(2) as u32,
        move |at| {
            if let Some(&(depth, _)) = vr::DEPTHS.get(at as usize) {
                shared.borrow_mut().vr_depth = depth;
                save(&shared);
            }
        },
    ));
    group
}

/// NVIDIA's files, as the page shows them: the row that says what is
/// installed, and the way to get them.
#[derive(Clone)]
struct DlssFiles {
    stored: adw::ActionRow,
    delete: gtk::Button,
    area: gtk::Box,
    bar: gtk::ProgressBar,
    line: gtk::Label,
    /// The settings that ask for them: one download at a time.
    askers: Rc<RefCell<Vec<gtk::Widget>>>,
}

impl DlssFiles {
    fn new() -> DlssFiles {
        let (stored, delete) = button_row("Installed", "", "Delete");
        delete.add_css_class("destructive-action");
        let (area, bar, line) = progress_area();
        let files = DlssFiles {
            stored,
            delete,
            area,
            bar,
            line,
            askers: Rc::default(),
        };
        files.describe();
        files
    }

    fn describe(&self) {
        let installed = dlss::installed();
        self.stored.set_subtitle(&match &installed {
            Some(path) => format!("Version {}, bridge in {}", dlss::VERSION, path.display()),
            None => "Not installed".to_string(),
        });
        self.delete.set_sensitive(installed.is_some());
    }

    fn set_askers_sensitive(&self, on: bool) {
        for asker in self.askers.borrow().iter() {
            asker.set_sensitive(on);
        }
    }

    /// Show NVIDIA's license, and download the files once it is accepted.
    /// `done` runs only if they are then installed.
    fn obtain(&self, done: impl Fn() + 'static) {
        self.set_askers_sensitive(false);
        self.line.set_visible(true);
        self.line.set_text("Getting NVIDIA's license");
        self.bar.set_visible(false);
        let files = self.clone();
        let done = Rc::new(done);
        let license = || dlss::ready().and_then(|_| dlss::license());
        on_thread(license, move |text| {
            let text = match text {
                Ok(text) => text,
                Err(e) => {
                    files.set_askers_sensitive(true);
                    files.line.set_text(&e);
                    return;
                }
            };
            files.line.set_text("");
            let near = files.stored.clone();
            ask_license(&near, &text, move |accepted| {
                if !accepted {
                    files.set_askers_sensitive(true);
                    return;
                }
                let (shown, done) = (files.clone(), done.clone());
                download(&files.bar, &files.line, move |worked| {
                    if worked {
                        done();
                    }
                    shown.set_askers_sensitive(true);
                    shown.describe();
                });
            });
        });
    }
}

/// FSR's frame generation, which is part of Rosemary.
fn fsr_frames_row(config: &Shared) -> adw::SwitchRow {
    let shared = config.clone();
    switch_row(
        "FSR frame generation",
        "Shows a frame made by AMD FSR between each two the game draws, on any GPU. Adds a \
         little input lag, and runs instead of any other frame generation",
        config.borrow().fsr_frame_generation,
        move |on| {
            shared.borrow_mut().fsr_frame_generation = on;
            save(&shared);
        },
    )
}

/// What cleans up the scene and enlarges it, and frame generation.
/// Picking something of NVIDIA's the first time shows NVIDIA's license, and
/// downloads NVIDIA's libraries once it is accepted.
fn upscaling_groups(config: &Shared) -> Vec<adw::PreferencesGroup> {
    let nvidia = dlss::available();
    let can_install = nvidia && !crate::paths::in_flatpak();
    let files = DlssFiles::new();
    // Set while a setting is moved back by the code, so that is not taken as
    // the player's own change.
    let quiet = Rc::new(Cell::new(false));

    let mut choices = vec![Upscaler::Off, Upscaler::Fsr];
    if can_install {
        choices.push(Upscaler::Dlss);
    }
    let position = {
        let choices = choices.clone();
        // One left on before an update of NVIDIA's files shows as off.
        move |config: &Config| {
            let picked = upscaler::picked(config);
            let usable = picked != Upscaler::Dlss || dlss::installed().is_some();
            let at = choices.iter().position(|&choice| choice == picked);
            at.filter(|_| usable).unwrap_or(0) as u32
        }
    };
    let labels: Vec<&str> = choices.iter().map(|choice| choice.label()).collect();
    let picker = combo_row(
        "Upscaler",
        "FSR runs on any GPU; DLSS needs a GeForce RTX card",
        &labels,
        position(&config.borrow()),
        |_| {},
    );
    let show_picked = {
        let (config, picker, quiet) = (config.clone(), picker.clone(), quiet.clone());
        move || {
            let at = position(&config.borrow());
            quiet.set(true);
            picker.set_selected(at);
            quiet.set(false);
        }
    };
    {
        let (config, files, quiet) = (config.clone(), files.clone(), quiet.clone());
        let show_picked = show_picked.clone();
        picker.connect_selected_notify(move |row| {
            let Some(&choice) = choices.get(row.selected() as usize) else {
                return;
            };
            if quiet.get() {
                return;
            }
            if choice != Upscaler::Dlss || dlss::installed().is_some() {
                upscaler::pick(&mut config.borrow_mut(), choice);
                save(&config);
                return;
            }
            // As it was until the license is accepted and the download done.
            show_picked();
            let (config, show_picked) = (config.clone(), show_picked.clone());
            files.obtain(move || {
                // Frame generation left on before shows as off: it stays off.
                config.borrow_mut().dlss_frame_generation = false;
                upscaler::pick(&mut config.borrow_mut(), Upscaler::Dlss);
                save(&config);
                show_picked();
            });
        });
    }
    let labels = upscaler::MODES.map(|mode| mode.label);
    let picked = upscaler::mode(&config.borrow());
    let mode = {
        let config = config.clone();
        combo_row(
            "Mode",
            // Short: a longer one leaves the picked mode no room.
            "Smaller modes draw fewer pixels, for more FPS",
            &labels,
            picked as u32,
            move |at| {
                if let Some(mode) = upscaler::MODES.get(at as usize) {
                    config.borrow_mut().dlss_mode = mode.id.into();
                    save(&config);
                }
            },
        )
    };
    let upscaling = group(
        "Upscaling and frame generation (experimental)",
        "Cleans up edges and flicker in the scene, and enlarges a scene drawn smaller. Menus and \
         text keep their full size. Roblox's lowest graphics levels run without it",
    );
    upscaling.add(&picker);
    upscaling.add(&mode);
    let fsr_frames = fsr_frames_row(config);
    upscaling.add(&fsr_frames);
    if !nvidia {
        return vec![upscaling];
    }

    let dlss_group = group(
        "NVIDIA DLSS (experimental)",
        &format!(
            "Ginrose does not come with it: when you pick DLSS or turn on its frame generation, \
             NVIDIA's files are downloaded from NVIDIA and Ginrose's bridge to them is built \
             with your C++ compiler. {}",
            dlss::NOTICE
        ),
    );
    if !can_install {
        let row = adw::ActionRow::new();
        row.set_title("Not in the Flatpak");
        row.set_subtitle(dlss::NOT_IN_FLATPAK);
        dlss_group.add(&row);
        return vec![upscaling, dlss_group];
    }
    let generation = switch_row(
        "DLSS frame generation",
        "Shows frames made by DLSS between each two the game draws",
        dlss::installed().is_some()
            && config.borrow().dlss_frame_generation
            && !config.borrow().fsr_frame_generation,
        |_| {},
    );
    // One generator at a time: turning one on turns the other off.
    {
        let generation = generation.clone();
        fsr_frames.connect_active_notify(move |switch| {
            if switch.is_active() {
                generation.set_active(false);
            }
        });
    }
    let show_generation = {
        let (generation, quiet) = (generation.clone(), quiet.clone());
        move |on: bool| {
            quiet.set(true);
            generation.set_active(on);
            quiet.set(false);
        }
    };
    files
        .askers
        .borrow_mut()
        .extend([picker.upcast(), generation.clone().upcast()]);
    {
        let (config, files, quiet) = (config.clone(), files.clone(), quiet.clone());
        let (show_generation, show_picked) = (show_generation.clone(), show_picked.clone());
        generation.connect_active_notify(move |switch| {
            if quiet.get() {
                return;
            }
            let on = switch.is_active();
            if !on || dlss::installed().is_some() {
                config.borrow_mut().dlss_frame_generation = on;
                save(&config);
                if on {
                    fsr_frames.set_active(false);
                }
                return;
            }
            show_generation(false);
            let (config, fsr_frames) = (config.clone(), fsr_frames.clone());
            let (show_generation, show_picked) = (show_generation.clone(), show_picked.clone());
            files.obtain(move || {
                // DLSS picked before shows as off: it stays off.
                config.borrow_mut().dlss_picture = false;
                config.borrow_mut().dlss_frame_generation = true;
                save(&config);
                fsr_frames.set_active(false);
                show_generation(true);
                show_picked();
            });
        });
    }
    {
        let (config, files) = (config.clone(), files.clone());
        files.delete.clone().connect_clicked(move |_| {
            config.borrow_mut().dlss_picture = false;
            config.borrow_mut().dlss_frame_generation = false;
            save(&config);
            show_generation(false);
            show_picked();
            if let Err(e) = dlss::remove() {
                files.line.set_text(&format!("Could not delete it: {e}"));
            }
            files.describe();
        });
    }
    let labels = dlss::FRAMES.map(|frames| format!("{frames}x"));
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let picked = dlss::FRAMES
        .iter()
        .position(|&frames| frames == config.borrow().dlss_frames)
        .unwrap_or(0);
    let frames = {
        let config = config.clone();
        combo_row(
            "Frames",
            "Frames on screen for each one Roblox draws. Each extra frame adds a little input \
             lag, and frames past your monitor's refresh rate are not shown",
            &labels,
            picked as u32,
            move |at| {
                if let Some(&frames) = dlss::FRAMES.get(at as usize) {
                    config.borrow_mut().dlss_frames = frames;
                    save(&config);
                }
            },
        )
    };
    // GeForce RTX 40 cards and newer make frames, and only RTX 50 ones more
    // than 2x.
    let card = gpu::in_use(&config.borrow().gpu);
    if card.as_ref().is_some_and(|gpu| gpu.makes_frames()) {
        dlss_group.add(&generation);
    }
    if card.is_some_and(|gpu| gpu.makes_several_frames()) {
        dlss_group.add(&frames);
    }
    dlss_group.add(&files.stored);
    dlss_group.add(&files.area);
    vec![upscaling, dlss_group]
}

/// NVIDIA's license, to scroll through and accept or not. Only an adult can
/// accept it, or a parent or guardian for a minor: the dialog says so.
fn ask_license(near: &impl IsA<gtk::Widget>, text: &str, answer: impl Fn(bool) + 'static) {
    let dialog = adw::AlertDialog::new(
        Some("NVIDIA RTX SDKs License"),
        Some(&format!(
            "{} It comes under NVIDIA's license, not Ginrose's. Only an adult can accept it; \
             if you are under the age of majority where you live, a parent or guardian must \
             accept it for you.",
            dlss::NOTICE
        )),
    );
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.buffer().set_text(text);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&view)
        .min_content_height(320)
        .min_content_width(520)
        .build();
    dialog.set_extra_child(Some(&scrolled));
    dialog.add_responses(&[("cancel", "Cancel"), ("accept", "Accept and Download")]);
    dialog.set_response_appearance("accept", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(None, move |_, response| answer(response == "accept"));
    dialog.present(near.root().as_ref());
}

/// Download the library with the progress shown; `done` gets whether it
/// worked.
fn download(bar: &gtk::ProgressBar, line: &gtk::Label, done: impl FnOnce(bool) + 'static) {
    bar.set_visible(true);
    let (tx, rx) = std::sync::mpsc::channel::<(String, Option<f64>)>();
    let (shown_bar, shown_line) = (bar.clone(), line.clone());
    glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        loop {
            match rx.try_recv() {
                Ok((text, fraction)) => {
                    shown_line.set_text(&text);
                    if let Some(fraction) = fraction {
                        shown_bar.set_fraction(fraction);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(_) => return glib::ControlFlow::Break,
            }
        }
    });
    let (bar, line) = (bar.clone(), line.clone());
    on_thread(
        move || dlss::install(&|text, fraction| drop(tx.send((text.to_string(), fraction)))),
        move |result| {
            bar.set_visible(false);
            match result {
                Ok(_) => {
                    line.set_text("");
                    done(true);
                }
                Err(e) => {
                    line.set_text(&e);
                    done(false);
                }
            }
        },
    );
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
