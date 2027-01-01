//! Settings for how the game looks and how many frames it draws: Ginrose's
//! Picture and Frame rate sections, and Ginrose Studio's Graphics tab.

use adw::prelude::*;
use gtk::glib;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{
    QUALITIES, Shared, button_row, combo_row, details, group, on_thread, position_row,
    progress_area, rosemary_switch, save, switch_row, tag,
};
use crate::config::Config;
use crate::upscaler::{self, Generator, Upscaler};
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

/// A list cuts a long name before the model, and GeForce or Radeon already
/// says whose card it is.
fn short_name(name: &str) -> &str {
    ["NVIDIA ", "AMD "]
        .iter()
        .find_map(|maker| name.strip_prefix(maker))
        .unwrap_or(name)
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
            1 => short_name(&gpu.name).to_string(),
            _ => format!("{} ({})", short_name(&gpu.name), gpu.pci),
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

/// When a frame is shown.
fn pacing_row(config: &Shared) -> adw::ComboRow {
    let studio = flavor::is_studio();
    let choices: &'static [Pacing] = match studio {
        true => &STUDIO_PACING,
        false => &PACING,
    };
    let selected = {
        let c = config.borrow();
        pacing_index(choices, c.vsync, &c.presentation)
    };
    let shared = config.clone();
    let row = combo_row(
        "Frame pacing",
        match studio {
            true => {
                "VSync keeps an editor that stays open for hours cool; the others draw as fast as they can"
            }
            false => "No tearing is smooth; lowest latency may tear",
        },
        &choices.iter().map(|(name, _, _)| *name).collect::<Vec<_>>(),
        selected,
        move |i| {
            let (_, vsync, presentation) = choices[i as usize];
            let mut c = shared.borrow_mut();
            c.vsync = vsync;
            c.presentation = presentation.to_string();
            drop(c);
            save(&shared);
        },
    );
    if !studio {
        details(&row, "VSync caps frames to the monitor.");
    }
    row
}

/// What the CPU does for more frames.
fn processor_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group("Processor", "");
    let shared = config.clone();
    group.add(&switch_row(
        "GameMode",
        match flavor::is_studio() {
            true => "Registers Studio with GameMode while it runs, for playtesting",
            false => "Registers Roblox with GameMode while it runs",
        },
        config.borrow().gamemode,
        move |on| {
            shared.borrow_mut().gamemode = on;
            save(&shared);
        },
    ));
    for index in [0, 5, 6, 4, 9] {
        group.add(&rosemary_switch(config, index));
    }
    group
}

pub fn mangohud_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group("MangoHud", "");
    let shared = config.clone();
    group.add(&switch_row(
        "MangoHud",
        "Its overlay, with the frame generation in use and the CPU and GPU",
        config.borrow().mangohud,
        move |on| {
            shared.borrow_mut().mangohud = on;
            save(&shared);
        },
    ));
    group
}

/// Ginrose Studio's tab.
pub fn studio_page(config: &Shared) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    let display = adw::PreferencesGroup::new();
    display.add(&gpu_setting(config));
    display.add(&pacing_row(config));
    page.add(&display);
    page.add(&processor_group(config));
    page.add(&mangohud_group(config));
    page.add(&hud_group(config));
    page.upcast()
}

/// The groups of Ginrose's Picture section, and of its Frame rate one. They
/// are made together: both can ask for NVIDIA's files.
pub fn sections(config: &Shared) -> [Vec<adw::PreferencesGroup>; 2] {
    let display = group("Display", "");
    display.add(&gpu_setting(config));
    display.add(&quality_row(config));
    let limits = group("Limits", "");
    limits.add(&cap_row(config));
    limits.add(&pacing_row(config));
    let (upscaling, generation) = scene_groups(config);
    [
        vec![display, upscaling, vr_group(config)],
        vec![limits, generation, processor_group(config)],
    ]
}

/// Roblox's frame cap.
fn cap_row(config: &Shared) -> adw::SpinRow {
    let cap = adw::SpinRow::with_range(0.0, 9999.0, 1.0);
    cap.set_title("Frame cap");
    cap.set_subtitle("9999 is uncapped; 0 keeps Roblox's own setting");
    cap.set_value(f64::from(config.borrow().frame_cap));
    let config = config.clone();
    cap.connect_value_notify(move |row| {
        config.borrow_mut().frame_cap = row.value() as u32;
        save(&config);
    });
    cap
}

fn quality_row(config: &Shared) -> adw::ComboRow {
    let shared = config.clone();
    combo_row(
        "Graphics quality",
        "Set before every launch",
        QUALITIES,
        u32::from(config.borrow().quality),
        move |i| {
            shared.borrow_mut().quality = i as u8;
            save(&shared);
        },
    )
}

/// Ginrose's own performance panel over the game, which needs ginrose-rosemary.
pub fn hud_group(config: &Shared) -> adw::PreferencesGroup {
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
    group.add(&position_row(
        "Panel position",
        crate::hud::position_index(&c.perf_hud_position),
        move |index| {
            shared.borrow_mut().perf_hud_position = crate::hud::position_name(index).to_string();
            save(&shared);
        },
    ));
    group
}

/// Roblox on a screen in a VR headset.
fn vr_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group(
        "VR screen",
        "Shows Roblox on a big screen in a VR headset too, with depth. It is not Roblox's own VR: \
         you play with the mouse, keyboard or controller, and games do not see the headset. Not \
         tested on a real headset yet, so please tell us how it goes",
    );
    group.set_header_suffix(Some(&tag("Looking for testing feedback")));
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

/// NVIDIA's files, as the settings show them: the row that says what is
/// installed, and the way to get them.
#[derive(Clone)]
struct DlssFiles {
    stored: adw::ActionRow,
    delete: gtk::Button,
    /// The settings that ask for them: one download at a time.
    askers: Rc<RefCell<Vec<gtk::Widget>>>,
}

impl DlssFiles {
    fn new() -> DlssFiles {
        let (stored, delete) = button_row("NVIDIA's files", "", "Delete");
        delete.add_css_class("destructive-action");
        let files = DlssFiles {
            stored,
            delete,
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

    /// Show NVIDIA's license, and download the files once it is accepted,
    /// with the progress in `bar` and `line`. `done` runs only if they are
    /// then installed.
    fn obtain(&self, bar: &gtk::ProgressBar, line: &gtk::Label, done: impl Fn() + 'static) {
        self.set_askers_sensitive(false);
        line.set_text("Getting NVIDIA's license");
        bar.set_visible(false);
        let (files, bar, line) = (self.clone(), bar.clone(), line.clone());
        let done = Rc::new(done);
        let license = || dlss::ready().and_then(|_| dlss::license());
        on_thread(license, move |text| {
            let text = match text {
                Ok(text) => text,
                Err(e) => {
                    files.set_askers_sensitive(true);
                    line.set_text(&e);
                    return;
                }
            };
            line.set_text("");
            let near = bar.clone();
            ask_license(&near, &text, move |accepted| {
                if !accepted {
                    files.set_askers_sensitive(true);
                    return;
                }
                let (shown, done) = (files.clone(), done.clone());
                download(&bar, &line, move |worked| {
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

/// A setting whose choice `nvidia` needs NVIDIA's files: picking it the first
/// time shows NVIDIA's license, and downloads them once it is accepted.
struct Choice<T: 'static> {
    title: &'static str,
    subtitle: &'static str,
    choices: Vec<T>,
    label: fn(T) -> &'static str,
    nvidia: T,
    /// The one in use. DLSS without its files, as after an update of them,
    /// is not in use.
    picked: fn(&Config) -> T,
    pick: fn(&mut Config, T),
}

impl<T: Copy + PartialEq> Choice<T> {
    /// The row, and what shows the setting again after something else
    /// changed it.
    fn row(
        self,
        config: &Shared,
        files: &DlssFiles,
        bar: &gtk::ProgressBar,
        line: &gtk::Label,
    ) -> (adw::ComboRow, Rc<dyn Fn()>) {
        let Choice {
            choices,
            nvidia,
            picked,
            pick,
            ..
        } = self;
        let position = {
            let choices = choices.clone();
            move |config: &Config| {
                let picked = picked(config);
                choices.iter().position(|&c| c == picked).unwrap_or(0) as u32
            }
        };
        let labels: Vec<&str> = choices.iter().map(|&choice| (self.label)(choice)).collect();
        let selected = position(&config.borrow());
        let row = combo_row(self.title, self.subtitle, &labels, selected, |_| {});
        files.askers.borrow_mut().push(row.clone().upcast());
        // Set while the code moves the row, which is not the player's choice.
        let quiet = Rc::new(Cell::new(false));
        let show: Rc<dyn Fn()> = {
            let (config, row, quiet) = (config.clone(), row.clone(), quiet.clone());
            Rc::new(move || {
                let at = position(&config.borrow());
                quiet.set(true);
                row.set_selected(at);
                quiet.set(false);
            })
        };
        let (config, files, shown) = (config.clone(), files.clone(), show.clone());
        let (bar, line) = (bar.clone(), line.clone());
        row.connect_selected_notify(move |row| {
            let Some(&choice) = choices.get(row.selected() as usize) else {
                return;
            };
            if quiet.get() {
                return;
            }
            if choice != nvidia || dlss::installed().is_some() {
                pick(&mut config.borrow_mut(), choice);
                save(&config);
                return;
            }
            // As it was until the license is accepted and the download done.
            shown();
            let (config, shown) = (config.clone(), shown.clone());
            files.obtain(&bar, &line, move || {
                let mut c = config.borrow_mut();
                // Anything of DLSS left on before shows as off: it stays off.
                c.dlss_picture = false;
                c.dlss_frame_generation = false;
                pick(&mut c, nvidia);
                drop(c);
                save(&config);
                shown();
            });
        });
        (row, show)
    }
}

/// What cleans up the scene and enlarges it, and what makes frames.
fn scene_groups(config: &Shared) -> (adw::PreferencesGroup, adw::PreferencesGroup) {
    let nvidia = dlss::available();
    let can_install = nvidia && !crate::paths::in_flatpak();
    let files = DlssFiles::new();
    // GeForce RTX 40 cards and newer make frames, and only RTX 50 ones more
    // than 2x.
    let card = gpu::in_use(&config.borrow().gpu);
    let makes_frames = can_install && card.as_ref().is_some_and(|gpu| gpu.makes_frames());
    let makes_several = can_install && card.is_some_and(|gpu| gpu.makes_several_frames());

    let upscaling = group(
        "Upscaling",
        "Cleans up edges and flicker in the scene, and enlarges a scene drawn smaller. Menus and \
         text keep their full size. Roblox's lowest graphics levels run without it",
    );
    upscaling.set_header_suffix(Some(&tag("Experimental")));
    let mut choices = vec![Upscaler::Off, Upscaler::Fsr];
    if can_install {
        choices.push(Upscaler::Dlss);
    }
    let (area, bar, line) = progress_area();
    let (upscaler_row, show_upscaler) = Choice {
        title: "Upscaler",
        subtitle: "FSR runs on any GPU; DLSS needs a GeForce RTX card",
        choices,
        label: Upscaler::label,
        nvidia: Upscaler::Dlss,
        picked: |config| match upscaler::picked(config) {
            Upscaler::Dlss if dlss::installed().is_none() => Upscaler::Off,
            picked => picked,
        },
        pick: upscaler::pick,
    }
    .row(config, &files, &bar, &line);
    if nvidia {
        details(
            &upscaler_row,
            &format!(
                "Ginrose does not come with DLSS: when you pick it, here or for frame generation, \
                 NVIDIA's files are downloaded from NVIDIA and Ginrose's bridge to them is built \
                 with your C++ compiler. {}",
                dlss::NOTICE
            ),
        );
    }
    upscaling.add(&upscaler_row);
    let shared = config.clone();
    upscaling.add(&combo_row(
        "Mode",
        // Short: a longer one leaves the picked mode no room.
        "Smaller modes draw fewer pixels, for more FPS",
        &upscaler::MODES.map(|mode| mode.label),
        upscaler::mode(&config.borrow()) as u32,
        move |at| {
            if let Some(mode) = upscaler::MODES.get(at as usize) {
                shared.borrow_mut().dlss_mode = mode.id.into();
                save(&shared);
            }
        },
    ));
    if nvidia && !can_install {
        let row = adw::ActionRow::new();
        row.set_title("No DLSS in the Flatpak");
        row.set_subtitle(dlss::NOT_IN_FLATPAK);
        upscaling.add(&row);
    }
    if can_install {
        upscaling.add(&files.stored);
    }
    upscaling.add(&area);

    let generation = group(
        "Frame generation",
        "Shows made-up frames between those Roblox draws: smoother, with a little more input lag",
    );
    generation.set_header_suffix(Some(&tag("Experimental")));
    let mut choices = vec![Generator::Off, Generator::Fsr];
    if makes_frames {
        choices.push(Generator::Dlss);
    }
    let smooth_motion = smooth_motion::available();
    if smooth_motion {
        choices.push(Generator::SmoothMotion);
    }
    let (area, frames_bar, frames_line) = progress_area();
    let (generator_row, show_generator) = Choice {
        title: "Generator",
        subtitle: "One at a time; FSR runs on any GPU",
        choices,
        label: Generator::label,
        nvidia: Generator::Dlss,
        picked: |config| upscaler::generator(config, dlss::installed().is_some()),
        pick: upscaler::pick_generator,
    }
    .row(config, &files, &frames_bar, &frames_line);
    if smooth_motion {
        details(
            &generator_row,
            "Smooth Motion is the NVIDIA driver's own and needs a GeForce RTX 40 or newer. It \
             helps most where Roblox draws less than half your monitor's refresh rate.",
        );
    }
    generation.add(&generator_row);
    if makes_several {
        generation.add(&dlss_frames_row(config));
    }
    generation.add(&area);

    let shared = config.clone();
    files.delete.clone().connect_clicked(move |_| {
        let mut c = shared.borrow_mut();
        c.dlss_picture = false;
        c.dlss_frame_generation = false;
        drop(c);
        save(&shared);
        show_upscaler();
        show_generator();
        if let Err(e) = dlss::remove() {
            line.set_text(&format!("Could not delete it: {e}"));
        }
        files.describe();
    });
    (upscaling, generation)
}

fn dlss_frames_row(config: &Shared) -> adw::ComboRow {
    let labels = dlss::FRAMES.map(|frames| format!("{frames}x"));
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let picked = dlss::FRAMES
        .iter()
        .position(|&frames| frames == config.borrow().dlss_frames)
        .unwrap_or(0);
    let shared = config.clone();
    let row = combo_row(
        "Frames",
        "With DLSS, for each one Roblox draws",
        &labels,
        picked as u32,
        move |at| {
            if let Some(&frames) = dlss::FRAMES.get(at as usize) {
                shared.borrow_mut().dlss_frames = frames;
                save(&shared);
            }
        },
    );
    details(
        &row,
        "Each extra frame adds a little input lag, and frames past your monitor's refresh rate \
         are not shown.",
    );
    row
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
