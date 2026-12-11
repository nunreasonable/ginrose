//! The System tab: Rosemary, Roblox, input, this machine and help. Ginrose
//! Studio's has its links and folders too.

use std::rc::Rc;

use adw::prelude::*;

use super::{
    Shared, butter_row, button_row, combo_row, group, on_thread, open_path, progress_area,
    rosemary_switch, save, switch_row,
};
use crate::config::Config;
use crate::rosemary::{self, Source};
use crate::setup::in_background;
use crate::{flavor, integrity, launch, paths, roblox};

/// Where Rosemary comes from, as the source row lists it on this system. The
/// official one is released only as a Linux AppImage; ginrose-rosemary and its
/// dev build also for FreeBSD, where the dev build says so when it has none;
/// none runs on OpenBSD yet. Beside a Rosemary that comes with Studio, only a
/// file of the user's.
fn sources() -> Vec<Option<Source>> {
    let mut sources = Vec::new();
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
        Some(Source::Dev) => "ginrose-rosemary dev",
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
    // With none yet, the one to download.
    let current = match rosemary::kind(&config.borrow()) {
        Some("ginrose-rosemary") | None => Some(Source::Ginrose),
        Some("ginrose-rosemary dev") => Some(Source::Dev),
        Some("official") => Some(Source::Official),
        Some(_) => None,
    };
    let labels: Vec<&str> = sources.iter().map(|s| source_label(*s)).collect();
    let selected = sources.iter().position(|s| *s == current).unwrap_or(0);
    let (download_row, download) = button_row("Download or update", "", "Download");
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
        let sources = sources.clone();
        move |index: u32| {
            let source = sources[index as usize];
            download_row.set_visible(source.is_some());
            path.set_visible(source.is_none());
            if let Some(butter) = &butter {
                butter.set_visible(source.is_none());
            }
            download_row.set_subtitle(match source {
                Some(Source::Ginrose) => "From Ginrose's latest release",
                Some(Source::Dev) => {
                    "Follows the dev_production branch: newer fixes, and it may break. Press Download to update it. To go back, pick ginrose-rosemary"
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
            let (button, config, in_use, line_done) =
                (button.clone(), config.clone(), in_use.clone(), line.clone());
            in_background(
                &bar,
                &line,
                move |progress| rosemary::download(source, progress),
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

fn input_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group("Input and window", "");
    let studio = flavor::is_studio();
    let shared = config.clone();
    let (title, subtitle) = match studio {
        true => (
            "Control as Command",
            "Ctrl does what Command does on a Mac, as in Studio on Windows",
        ),
        false => (
            "Control for copy and paste",
            "Ctrl+A/C/V/X/Z act as Command, as the Mac client expects",
        ),
    };
    group.add(&switch_row(
        title,
        subtitle,
        config.borrow().control_edit_keys,
        move |on| {
            shared.borrow_mut().control_edit_keys = on;
            save(&shared);
        },
    ));
    // In Studio Control-click adds to a selection, as Command-click on a Mac.
    let first = if studio { 2 } else { 1 };
    for index in (first..4).chain([7, 8]) {
        group.add(&rosemary_switch(config, index));
    }
    group
}

fn machine_group(config: &Shared) -> adw::PreferencesGroup {
    let group = group("This machine", "");
    let shared = config.clone();
    group.add(&switch_row(
        "Pause video wallpaper",
        "Through mpvpaper's pause list",
        config.borrow().pause_wallpaper,
        move |on| {
            shared.borrow_mut().pause_wallpaper = on;
            save(&shared);
        },
    ));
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
    let app = app.clone();
    setup.connect_clicked(move |button| {
        let next = app.clone();
        crate::setup::window(&app, move || match flavor::is_studio() {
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

pub fn page(config: &Shared, toasts: &adw::ToastOverlay, app: &adw::Application) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    page.add(&rosemary_group(config));
    page.add(&roblox_group(config));
    page.add(&input_group(config));
    if !paths::in_flatpak() {
        page.add(&machine_group(config));
    }
    if flavor::is_studio() {
        page.add(&super::integrations::links_group(toasts));
    }
    page.add(&help_group(config, toasts, app));
    if flavor::is_studio() {
        page.add(&folders_group());
    }
    page.upcast()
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
