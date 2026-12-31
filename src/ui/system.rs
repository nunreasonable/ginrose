//! Settings for Rosemary, Roblox, input, this machine and help: Ginrose's
//! Controls and sound and System sections, and Ginrose Studio's System tab.

use std::rc::Rc;

use adw::prelude::*;

use super::{
    Shared, butter_row, button_row, combo_row, details, group, on_thread, open_path, progress_area,
    rosemary_switch, save, switch_row,
};
use crate::config::Config;
use crate::rosemary::{self, Source};
use crate::setup::in_background;
use crate::update::{self, Update};
use crate::{flavor, integrity, launch, paths, roblox};

/// Where Rosemary comes from, as the source row lists it on this system. The
/// official one is released only as a Linux AppImage; ginrose-rosemary's
/// builds also for FreeBSD, where a channel says so when it has none; none
/// runs on OpenBSD yet. Beside a Rosemary that comes with Studio, only a file
/// of the user's. Ginrose Arthemis runs only Arthemis and Nikkhea.
fn sources() -> Vec<Option<Source>> {
    let mut sources = Vec::new();
    if flavor::is_arthemis() {
        return vec![Some(Source::Arthemis), Some(Source::Dev)];
    }
    if paths::shipped_rosemary().is_some() {
        return vec![None];
    }
    if !cfg!(target_os = "openbsd") {
        sources.push(Some(Source::Ginrose));
        sources.push(Some(Source::Dev));
    }
    if cfg!(target_os = "linux") {
        sources.push(Some(Source::Official));
    }
    sources.push(None);
    sources
}

fn source_label(source: Option<Source>) -> &'static str {
    match source {
        Some(Source::Ginrose) => "ginrose-rosemary (recommended)",
        Some(Source::Dev) => "Nikkhea (dev_production)",
        Some(Source::Arthemis) => "Arthemis (dev_unstable)",
        Some(Source::Official) => "Official",
        None => "Custom file",
    }
}

/// Fill `row` with the Rosemary in use and its version, found on a thread.
fn describe_rosemary(row: &adw::ActionRow, config: &Config) {
    let Some(path) = config.rosemary_path() else {
        row.set_subtitle("Rosemary not found");
        return;
    };
    let kind = rosemary::kind_of(&path);
    row.set_subtitle(&format!("{kind} · {}", path.display()));
    let row = row.clone();
    on_thread(
        move || rosemary::version(&path).map(|v| (v, path)),
        move |found| {
            if let Some((version, path)) = found {
                row.set_subtitle(&format!("{kind} · {version} · {}", path.display()));
            }
        },
    );
}

/// The ginrose-rosemary release to download: the newest, or one kept, as
/// `config` has it. The releases are looked up on a thread.
fn version_row(config: &Shared) -> adw::ComboRow {
    const NEWEST: &str = "Newest";
    let row = adw::ComboRow::builder()
        .title("Version")
        .subtitle("Looking up the releases")
        .model(&gtk::StringList::new(&[NEWEST]))
        .build();
    let config = config.clone();
    let filled = row.clone();
    on_thread(
        || rosemary::releases(Source::Ginrose),
        move |found| {
            let releases = match found {
                Ok(releases) => releases,
                Err(e) => {
                    filled.set_subtitle(&e);
                    return;
                }
            };
            let newest = releases.iter().find(|r| r.runs_here());
            let mut labels = vec![match newest {
                Some(release) => format!("{NEWEST} ({})", release.version()),
                None => NEWEST.to_string(),
            }];
            labels.extend(releases.iter().map(|release| match &release.needs {
                Some(needs) if !release.runs_here() => {
                    format!("{} (needs Ginrose {needs})", release.version())
                }
                _ => release.version().to_string(),
            }));
            let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
            filled.set_model(Some(&gtk::StringList::new(&labels)));
            let kept = config.borrow().rosemary_version.clone();
            let selected = releases
                .iter()
                .position(|r| r.tag == kept)
                .map_or(0, |i| i + 1);
            filled.set_selected(selected as u32);
            filled.set_subtitle("Newest updates when a release comes out; a version picked stays");
            filled.connect_selected_notify(move |row| {
                let index = row.selected() as usize;
                config.borrow_mut().rosemary_version = match index {
                    0 => String::new(),
                    _ => releases[index - 1].tag.clone(),
                };
                save(&config);
            });
        },
    );
    row
}

/// Offer, in a toast, the newer build when the one in use follows its
/// channel's newest.
pub fn offer_update(config: &Shared, toasts: &adw::ToastOverlay) {
    let snapshot = config.borrow().clone();
    let toasts = toasts.clone();
    on_thread(
        move || rosemary::update(&snapshot),
        move |found| {
            let Some((source, release)) = found else {
                return;
            };
            let toast = adw::Toast::builder()
                .title(format!("{} {} is out", source.label(), release.version()))
                .button_label("Update")
                .timeout(0)
                .build();
            let shown = toasts.clone();
            toast.connect_button_clicked(move |_| {
                let (shown, tag) = (shown.clone(), release.tag.clone());
                on_thread(
                    move || rosemary::download(source, Some(&tag), &|_, _| {}),
                    move |result| {
                        shown.add_toast(adw::Toast::new(&match result {
                            Ok(_) => format!("{} is up to date", source.label()),
                            Err(e) => format!("Could not update {}: {e}", source.label()),
                        }));
                    },
                );
            });
            toasts.add_toast(toast);
        },
    );
}

/// This launcher's own version, and the button that updates it: it looks for
/// a release, then installs what it found, then restarts. The first look is
/// at the start, and a toast tells of what it finds.
fn launcher_group(toasts: &adw::ToastOverlay, app: &adw::Application) -> adw::PreferencesGroup {
    #[derive(Clone)]
    enum Next {
        Check,
        Install(Update),
        Restart,
    }
    let name = flavor::current().name();
    let group = group(name, "");
    let (row, button) = button_row("Version", update::version(), "Check for updates");
    let (area, bar, line) = progress_area();
    group.add(&row);
    group.add(&area);
    let next = Rc::new(std::cell::RefCell::new(Next::Check));
    let set = {
        let (next, button) = (next.clone(), button.clone());
        Rc::new(move |step: Next| {
            button.set_sensitive(true);
            button.set_label(match &step {
                Next::Check => "Check for updates",
                Next::Install(update) if update.replaces => "Update",
                Next::Install(_) => "Open release",
                Next::Restart => "Restart",
            });
            *next.borrow_mut() = step;
        })
    };
    // A toast's button clicks the row's, so it goes once that is clicked.
    let shown = Rc::new(std::cell::RefCell::new(None::<adw::Toast>));
    let tell = {
        let (toasts, button, shown) = (toasts.clone(), button.clone(), shown.clone());
        move |title: String| {
            let toast = adw::Toast::builder()
                .title(title)
                .button_label(button.label().unwrap_or_default())
                .priority(adw::ToastPriority::High)
                .timeout(0)
                .build();
            let button = button.clone();
            toast.connect_button_clicked(move |_| button.emit_clicked());
            *shown.borrow_mut() = Some(toast.clone());
            toasts.add_toast(toast);
        }
    };
    let look = {
        let (set, button, line, tell) = (set.clone(), button.clone(), line.clone(), tell.clone());
        Rc::new(move |starting: bool| {
            button.set_sensitive(false);
            let (set, line, tell) = (set.clone(), line.clone(), tell.clone());
            on_thread(update::check, move |found| match found {
                Ok(Some(update)) => {
                    let title = format!("{name} {} is out", update.version);
                    line.set_text(&match update.replaces {
                        true => title.clone(),
                        false => format!(
                            "{title}. A package installed this one, so it is updated the same way"
                        ),
                    });
                    // Another package may take days to follow a release; the
                    // Flatpak comes from the release itself.
                    let offered = update.replaces || paths::in_flatpak();
                    set(Next::Install(update));
                    if starting && offered {
                        tell(title);
                    }
                }
                Ok(None) => {
                    set(Next::Check);
                    if !starting {
                        line.set_text("This is the newest version");
                    }
                }
                Err(e) => {
                    set(Next::Check);
                    if !starting {
                        line.set_text(&e);
                    }
                }
            });
        })
    };
    look(true);
    let (toasts, app) = (toasts.clone(), app.clone());
    button.connect_clicked(move |button| {
        let toast = shown.borrow_mut().take();
        if let Some(toast) = toast {
            toast.dismiss();
        }
        let step = next.borrow().clone();
        match step {
            Next::Check => look(false),
            Next::Install(update) if !update.replaces => {
                let window = button.root().and_downcast::<gtk::Window>();
                gtk::UriLauncher::new(&update.page).launch(
                    window.as_ref(),
                    None::<&gtk::gio::Cancellable>,
                    |_| {},
                );
            }
            Next::Install(update) => {
                button.set_sensitive(false);
                let (set, tell, toasts, line_done) =
                    (set.clone(), tell.clone(), toasts.clone(), line.clone());
                let wanted = update.clone();
                in_background(
                    &bar,
                    &line,
                    move |progress| update::install(&wanted, progress),
                    move |result| match result {
                        Ok(()) => {
                            let text = format!("{name} {} is installed", update.version);
                            line_done.set_text(&format!("{text}. Restart to use it"));
                            set(Next::Restart);
                            tell(text);
                        }
                        Err(e) => {
                            line_done.set_text(&e);
                            toasts.add_toast(adw::Toast::new(&format!(
                                "Could not update {name}: {e}"
                            )));
                            set(Next::Install(update));
                        }
                    },
                );
            }
            // The launcher follows a running Roblox until it closes.
            Next::Restart if !launch::running_builds().is_empty() => {
                toasts.add_toast(adw::Toast::new(&format!(
                    "Close {} first",
                    flavor::current().client()
                )));
            }
            Next::Restart => {
                update::restart_after_quit();
                app.quit();
            }
        }
    });
    group
}

fn rosemary_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group("Rosemary", "What runs the Mac client on this system");
    let in_use = adw::ActionRow::builder()
        .title("In use")
        .subtitle_selectable(true)
        .build();
    describe_rosemary(&in_use, &config.borrow());
    // Ginrose only runs the Rosemary its package comes with; Studio runs any
    // the user gives it.
    if paths::shipped_rosemary().is_some() && !flavor::is_studio() {
        group.add(&in_use);
        return group;
    }
    let sources = sources();
    // With none yet, the first one to download.
    let current = match rosemary::kind(&config.borrow()) {
        None => sources[0],
        Some(kind) => [
            Source::Official,
            Source::Ginrose,
            Source::Dev,
            Source::Arthemis,
        ]
        .into_iter()
        .find(|source| source.label() == kind),
    };
    let labels: Vec<&str> = sources.iter().map(|s| source_label(*s)).collect();
    let selected = sources.iter().position(|s| *s == current).unwrap_or(0);
    let (download_row, download) = button_row("Download or update", "", "Download");
    let version = version_row(config);
    let path = adw::EntryRow::builder()
        .title("Rosemary binary")
        .text(&config.borrow().rosemary)
        .show_apply_button(true)
        .build();
    let (area, bar, line) = progress_area();
    let apply_path = {
        let (config, in_use, line) = (config.clone(), in_use.clone(), line.clone());
        Rc::new(move |text: String| {
            config.borrow_mut().rosemary = text;
            save(&config);
            line.set_text(match config.borrow().rosemary_path() {
                Some(_) => "",
                None => "That file does not exist",
            });
            describe_rosemary(&in_use, &config.borrow());
        })
    };
    {
        let apply_path = apply_path.clone();
        path.connect_apply(move |row| apply_path(row.text().trim().to_string()));
    }
    let choose = gtk::Button::from_icon_name("document-open-symbolic");
    choose.set_valign(gtk::Align::Center);
    choose.add_css_class("flat");
    choose.set_tooltip_text(Some("Choose a Rosemary binary"));
    {
        let (path, apply_path) = (path.clone(), apply_path.clone());
        choose.connect_clicked(move |button| {
            let dialog = gtk::FileDialog::builder().title("Choose Rosemary").build();
            let window = button.root().and_downcast::<gtk::Window>();
            let (path, apply_path) = (path.clone(), apply_path.clone());
            dialog.open(
                window.as_ref(),
                None::<&gtk::gio::Cancellable>,
                move |result| {
                    if let Ok(file) = result
                        && let Some(chosen) = file.path()
                    {
                        let text = chosen.to_string_lossy().into_owned();
                        path.set_text(&text);
                        apply_path(text);
                    }
                },
            );
        });
    }
    path.add_suffix(&choose);
    let butter = {
        let (path, apply_path) = (path.clone(), apply_path.clone());
        butter_row(&config.borrow().rosemary, move |text| {
            path.set_text(&text);
            apply_path(text);
        })
    };
    // Custom shows the file rows; a download source, its button.
    let show = {
        let (download_row, path, butter) = (download_row.clone(), path.clone(), butter.clone());
        let version = version.clone();
        let sources = sources.clone();
        move |index: u32| {
            let source = sources[index as usize];
            download_row.set_visible(source.is_some());
            version.set_visible(source == Some(Source::Ginrose));
            path.set_visible(source.is_none());
            if let Some(butter) = &butter {
                butter.set_visible(source.is_none());
            }
            download_row.set_subtitle(match source {
                Some(Source::Ginrose) => "From ginrose-rosemary's releases, the version above",
                Some(Source::Dev) => {
                    "Nikkhea, the newest build of the dev_production branch: fixes that worked in Arthemis, before a release. It may break"
                }
                Some(Source::Arthemis) => {
                    "Arthemis, the newest build of the dev_unstable branch: everything new, tested on one machine. It may break or crash"
                }
                Some(Source::Official) => "From microlift/rosemary's latest release",
                None => "",
            });
        }
    };
    // Choosing a source that is already downloaded uses it.
    let source_row = {
        let (config, in_use, sources, show) = (
            config.clone(),
            in_use.clone(),
            sources.clone(),
            show.clone(),
        );
        combo_row("Source", "", &labels, selected as u32, move |i| {
            show(i);
            let bundled = paths::bundled_rosemary();
            let ready = sources[i as usize]
                .is_some_and(|s| bundled.is_file() && rosemary::kind_of(&bundled) == s.label());
            if ready && !config.borrow().rosemary.is_empty() {
                config.borrow_mut().rosemary.clear();
                save(&config);
                describe_rosemary(&in_use, &config.borrow());
            }
        })
    };
    show(selected as u32);
    source_row.set_visible(sources.len() > 1);
    {
        let (config, in_use, source_row) = (config.clone(), in_use.clone(), source_row.clone());
        download.connect_clicked(move |button| {
            let Some(source) = sources[source_row.selected() as usize] else {
                return;
            };
            button.set_sensitive(false);
            let kept = config.borrow().rosemary_version.clone();
            let version = (source == Source::Ginrose && !kept.is_empty()).then_some(kept);
            let (button, config, in_use, line_done) =
                (button.clone(), config.clone(), in_use.clone(), line.clone());
            in_background(
                &bar,
                &line,
                move |progress| rosemary::download(source, version.as_deref(), progress),
                move |result| {
                    button.set_sensitive(true);
                    match result {
                        Ok((_, current)) => {
                            config.borrow_mut().rosemary.clear();
                            save(&config);
                            line_done.set_text(if current {
                                "Already current"
                            } else {
                                "Rosemary is ready"
                            });
                        }
                        Err(e) => line_done.set_text(&e),
                    }
                    describe_rosemary(&in_use, &config.borrow());
                },
            );
        });
    }
    group.add(&source_row);
    group.add(&version);
    group.add(&download_row);
    group.add(&path);
    if let Some(butter) = &butter {
        group.add(butter);
    }
    group.add(&in_use);
    group.add(&area);
    group
}

fn roblox_version() -> String {
    roblox::installed().map_or("Not installed yet".into(), |b| b.version)
}

fn roblox_group(config: &Shared) -> adw::PreferencesGroup {
    let client = flavor::current().client();
    let group = group(client, "");
    let shared = config.clone();
    group.add(&switch_row(
        "Update automatically",
        match flavor::is_studio() {
            true => "Check before opening it, unless one is already running",
            false => "Check before every launch",
        },
        config.borrow().auto_update,
        move |on| {
            shared.borrow_mut().auto_update = on;
            save(&shared);
        },
    ));
    let installed = adw::ActionRow::builder()
        .title("Installed")
        .subtitle(roblox_version())
        .build();
    let buttons = ["Update", "Verify", "Repair"].map(|label| {
        let button = gtk::Button::with_label(label);
        button.set_valign(gtk::Align::Center);
        installed.add_suffix(&button);
        button
    });
    buttons[1].set_tooltip_text(Some(&format!(
        "Check that {client} and the prefix are exactly as signed"
    )));
    buttons[2].set_tooltip_text(Some(&format!(
        "Close {client}, download it again and put the prefix's system files back. Your files and settings are kept"
    )));
    group.add(&installed);
    let (area, bar, line) = progress_area();
    group.add(&area);
    type Work = fn(roblox::Progress) -> Result<String, String>;
    let work: [Work; 3] = [
        |progress| {
            let build = roblox::ensure(true, progress)?;
            Ok(format!(
                "{} {} is installed",
                flavor::current().client(),
                build.version
            ))
        },
        |progress| {
            progress(
                &format!("Checking {} and the prefix", flavor::current().client()),
                None,
            );
            verified()
        },
        |progress| {
            launch::repair(progress)?;
            verified()
        },
    ];
    for (button, work) in buttons.iter().zip(work) {
        let (buttons, installed) = (buttons.clone(), installed.clone());
        let (bar, line) = (bar.clone(), line.clone());
        button.connect_clicked(move |_| {
            for b in &buttons {
                b.set_sensitive(false);
            }
            let (buttons, installed, line_done) =
                (buttons.clone(), installed.clone(), line.clone());
            in_background(&bar, &line, work, move |result| {
                for b in &buttons {
                    b.set_sensitive(true);
                }
                line_done.set_text(&result.unwrap_or_else(|e| e));
                installed.set_subtitle(&roblox_version());
            });
        });
    }
    group
}

/// What `ginrose verify` says, as one text; an error when something is off.
fn verified() -> Result<String, String> {
    let (ok, lines) = integrity::verify_installed();
    let text = lines
        .iter()
        .map(|l| l.split_once(':').map_or(l.as_str(), |(_, r)| r.trim()))
        .collect::<Vec<_>>()
        .join("\n");
    match ok {
        true => Ok(text),
        false => Err(text),
    }
}

/// Which keys do what Command does on a Mac.
fn control_keys_row(config: &Shared) -> adw::SwitchRow {
    let shared = config.clone();
    let (title, subtitle) = match flavor::is_studio() {
        true => (
            "Control as Command",
            "Ctrl does what Command does on a Mac, as in Studio on Windows",
        ),
        false => (
            "Control for copy and paste",
            "Ctrl+A, C, V, X and Z act as Command, as the Mac client expects",
        ),
    };
    switch_row(
        title,
        subtitle,
        config.borrow().control_edit_keys,
        move |on| {
            shared.borrow_mut().control_edit_keys = on;
            save(&shared);
        },
    )
}

/// The row that names the controllers, which the window fills in.
fn controllers_row() -> adw::ActionRow {
    adw::ActionRow::builder().title("Controllers").build()
}

/// The groups of Ginrose's Controls and sound section, and the row for the
/// controllers.
pub fn controls(config: &Shared) -> (Vec<adw::PreferencesGroup>, adw::ActionRow) {
    let keyboard = group("Keyboard", "");
    keyboard.add(&control_keys_row(config));
    keyboard.add(&rosemary_switch(config, 7));
    let mouse = group("Mouse", "");
    mouse.add(&rosemary_switch(config, 1));
    mouse.add(&rosemary_switch(config, 2));
    let devices = group("Devices", "");
    let controllers = controllers_row();
    devices.add(&controllers);
    devices.add(&microphone_row(config));
    (vec![keyboard, mouse, devices], controllers)
}

/// Ginrose Studio's, in one group. In Studio Control-click adds to a
/// selection, as Command-click on a Mac, so that has no switch.
fn studio_input_group(config: &Shared) -> (adw::PreferencesGroup, adw::ActionRow) {
    let group = group("Input and window", "");
    group.add(&control_keys_row(config));
    group.add(&microphone_row(config));
    for index in [2, 3, 7, 8] {
        group.add(&rosemary_switch(config, index));
    }
    let controllers = controllers_row();
    group.add(&controllers);
    (group, controllers)
}

/// "System default", then each microphone SDL lists. A saved one that is not
/// there now stays listed, so it is not lost.
fn microphone_row(config: &Shared) -> adw::ComboRow {
    let saved = config.borrow().microphone.clone();
    let mut names = vec![String::new()];
    names.extend(crate::microphone::list());
    let mut items: Vec<String> = names.clone();
    items[0] = "System default".into();
    if !names.contains(&saved) {
        items.push(format!("{saved} (not found)"));
        names.push(saved.clone());
    }
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    let selected = names.iter().position(|name| *name == saved).unwrap_or(0) as u32;
    let shared = config.clone();
    let row = combo_row(
        "Microphone",
        "For a default that Roblox does not find",
        &items,
        selected,
        move |i| {
            shared.borrow_mut().microphone = names[i as usize].clone();
            save(&shared);
        },
    );
    details(
        &row,
        "Such as a noise filter: choose the microphone the filter reads from. Needs \
         ginrose-rosemary built after December 12, 2026.",
    );
    row
}

/// Only outside the Flatpak, which cannot reach the wallpaper.
fn wallpaper_row(config: &Shared) -> adw::SwitchRow {
    let shared = config.clone();
    switch_row(
        "Pause video wallpaper",
        "Through mpvpaper's pause list",
        config.borrow().pause_wallpaper,
        move |on| {
            shared.borrow_mut().pause_wallpaper = on;
            save(&shared);
        },
    )
}

/// The windows Roblox opens, and the desktop behind them.
fn desktop_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group("Windows and desktop", "");
    group.add(&rosemary_switch(config, 3));
    group.add(&rosemary_switch(config, 8));
    if !paths::in_flatpak() {
        group.add(&wallpaper_row(config));
    }
    group
}

fn help_group(
    config: &Shared,
    toasts: &adw::ToastOverlay,
    app: &adw::Application,
) -> adw::PreferencesGroup {
    let group = group("Help", "");
    let (report_row, copy) = button_row(
        "Diagnostic",
        "The system, GPUs, Rosemary and settings, for a bug report. No tokens, and your home folder shows as ~",
        "Copy",
    );
    {
        let toasts = toasts.clone();
        copy.connect_clicked(move |button| {
            button.set_sensitive(false);
            let (button, toasts) = (button.clone(), toasts.clone());
            on_thread(crate::diagnostic::report, move |report| {
                button.set_sensitive(true);
                button.clipboard().set_text(&report);
                toasts.add_toast(adw::Toast::new("Diagnostic copied"));
            });
        });
    }
    group.add(&report_row);
    let (file_row, open) = button_row(
        "Settings file",
        &paths::config_file().display().to_string(),
        "Open",
    );
    file_row.set_subtitle_selectable(true);
    {
        let (config, toasts) = (config.clone(), toasts.clone());
        open.connect_clicked(move |button| {
            // The file is there to open even before anything was saved.
            if !paths::config_file().exists()
                && let Err(e) = config.borrow().save()
            {
                toasts.add_toast(adw::Toast::new(&format!(
                    "Could not save the settings: {e}"
                )));
                return;
            }
            open_path(button, &toasts, paths::config_file(), true);
        });
    }
    group.add(&file_row);
    let (setup_row, setup) = button_row("Setup", "Go through the first-run setup again", "Run");
    let setup_app = app.clone();
    setup.connect_clicked(move |button| {
        let next = setup_app.clone();
        crate::setup::window(&setup_app, move || match flavor::is_studio() {
            true => crate::studio_ui::main_window(&next),
            false => super::main_window(&next),
        });
        if let Some(window) = button.root().and_downcast::<gtk::Window>() {
            window.close();
        }
    });
    group.add(&setup_row);
    group
}

/// The logs and the way out, which Ginrose Studio has on its first tab.
fn add_logs_and_uninstall(
    group: &adw::PreferencesGroup,
    toasts: &adw::ToastOverlay,
    app: &adw::Application,
) {
    let (logs_row, logs) = button_row(
        "Logs",
        "What Roblox and Rosemary said on each launch",
        "Open",
    );
    let shown = toasts.clone();
    logs.connect_clicked(move |button| {
        let dir = paths::logs_dir();
        let _ = std::fs::create_dir_all(&dir);
        open_path(button, &shown, dir, false);
    });
    group.add(&logs_row);
    let uninstall = adw::ActionRow::builder()
        .title("Uninstall")
        .subtitle("Asks first, then removes everything Ginrose downloaded or saved")
        .build();
    let button = uninstall_button(toasts, app);
    button.set_valign(gtk::Align::Center);
    uninstall.add_suffix(&button);
    group.add(&uninstall);
}

/// Remove this app from the account, after asking. A small button for Ginrose
/// Studio's first tab and Ginrose's System section.
pub fn uninstall_button(toasts: &adw::ToastOverlay, app: &adw::Application) -> gtk::Button {
    let flavor = flavor::current();
    let button = gtk::Button::with_label("Uninstall");
    button.add_css_class("flat");
    button.add_css_class("error");
    button.set_halign(gtk::Align::Center);
    button.set_tooltip_text(Some(&format!(
        "Remove {} and everything it downloaded or saved",
        flavor.name()
    )));
    let (toasts, app) = (toasts.clone(), app.clone());
    button.connect_clicked(move |button| {
        let client = flavor.client();
        let dialog = adw::AlertDialog::new(
            Some(&format!("Uninstall {}?", flavor.name())),
            Some(&format!(
                "{client} closes if it is open. {client}, the prefix with every file in it, \
                 the settings, the logs and the menu entries are deleted. This cannot be undone."
            )),
        );
        dialog.add_responses(&[("cancel", "Cancel"), ("uninstall", "Uninstall")]);
        dialog.set_response_appearance("uninstall", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        let (asked, toasts, app) = (button.clone(), toasts.clone(), app.clone());
        dialog.connect_response(None, move |_, response| {
            if response != "uninstall" {
                return;
            }
            asked.set_sensitive(false);
            let (button, toasts, app) = (asked.clone(), toasts.clone(), app.clone());
            on_thread(crate::uninstall::run, move |result| match result {
                Ok(None) => app.quit(),
                Ok(Some(command)) => show_last_step(&button, &app, &command),
                Err(e) => {
                    button.set_sensitive(true);
                    toasts.add_toast(adw::Toast::new(&e));
                }
            });
        });
        dialog.present(button.root().as_ref());
    });
    button
}

/// Say how to remove the program, which this app cannot remove, then quit. The app
/// stays open until then: what it copies is gone from the clipboard once it
/// quits, unless a clipboard manager keeps it.
fn show_last_step(button: &gtk::Button, app: &adw::Application, command: &str) {
    let dialog = adw::AlertDialog::new(
        Some("One step left"),
        Some(&format!(
            "Everything {} saved is gone. Remove the program itself with:",
            flavor::current().name()
        )),
    );
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let text = gtk::Label::new(Some(command));
    text.add_css_class("monospace");
    text.set_selectable(true);
    text.set_wrap(true);
    text.set_hexpand(true);
    text.set_xalign(0.0);
    let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
    copy.set_tooltip_text(Some("Copy"));
    copy.set_valign(gtk::Align::Center);
    {
        let command = command.to_string();
        copy.connect_clicked(move |copy| copy.clipboard().set_text(&command));
    }
    line.append(&text);
    line.append(&copy);
    dialog.set_extra_child(Some(&line));
    dialog.add_response("close", "Close");
    let app = app.clone();
    dialog.connect_response(None, move |_, _| app.quit());
    dialog.present(button.root().as_ref());
}

/// The groups of Ginrose's System section.
pub fn groups(
    config: &Shared,
    toasts: &adw::ToastOverlay,
    app: &adw::Application,
) -> Vec<adw::PreferencesGroup> {
    let help = help_group(config, toasts, app);
    add_logs_and_uninstall(&help, toasts, app);
    vec![
        launcher_group(toasts, app),
        roblox_group(config),
        rosemary_group(config),
        desktop_group(config),
        help,
    ]
}

/// Ginrose Studio's tab, and its row for the controllers.
pub fn studio_page(
    config: &Shared,
    toasts: &adw::ToastOverlay,
    app: &adw::Application,
) -> (gtk::Widget, adw::ActionRow) {
    let page = adw::PreferencesPage::new();
    let (input, controllers) = studio_input_group(config);
    page.add(&launcher_group(toasts, app));
    page.add(&rosemary_group(config));
    page.add(&roblox_group(config));
    page.add(&input);
    if !paths::in_flatpak() {
        let machine = group("This machine", "");
        machine.add(&wallpaper_row(config));
        page.add(&machine);
    }
    page.add(&super::integrations::links_group(toasts));
    page.add(&help_group(config, toasts, app));
    page.add(&folders_group());
    (page.upcast(), controllers)
}

/// Where Studio keeps its things, to copy a path.
fn folders_group() -> adw::PreferencesGroup {
    let group = group("Folders", "");
    for (title, path) in [
        ("Prefix", paths::prefix()),
        ("Plugins", paths::studio_plugins()),
        ("Logs", paths::logs_dir()),
    ] {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(path.to_string_lossy())
            .use_markup(false)
            .subtitle_selectable(true)
            .build();
        group.add(&row);
    }
    group
}
