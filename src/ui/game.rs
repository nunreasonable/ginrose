//! The Game tab: FastFlags, per-game profiles and the asset overlay, each a
//! page of its own.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::Value;

use super::{Shared, combo_row, save, switch_row};
use crate::config::Profile;
use crate::{flags, integrity, overlay, paths, roblox};

pub fn page(config: &Shared, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let flags = adw::PreferencesPage::new();
    flags.add(&flags_group(config, toasts));
    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.add_titled(&flags, Some("flags"), "FastFlags");
    stack.add_titled(&profiles_page(config, toasts), Some("profiles"), "Profiles");
    stack.add_titled(&mods_page(config, toasts), Some("overlay"), "Asset overlay");
    let switcher = gtk::StackSwitcher::builder()
        .stack(&stack)
        .halign(gtk::Align::Center)
        .margin_top(12)
        .build();
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.append(&switcher);
    column.append(&stack);
    column.upcast()
}

/// One row per allowlisted flag: a switch that puts it in the file, and for a
/// number, the value it is set to.
fn flags_group(config: &Shared, toasts: &adw::ToastOverlay) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("FastFlags")
        .description("Only Roblox's allowlist; the client ignores anything else")
        .build();
    let preset = gtk::Button::with_label("Fast preset");
    preset.set_valign(gtk::Align::Center);
    group.set_header_suffix(Some(&preset));
    let mut switches = Vec::new();
    for flag in flags::ALLOWLIST {
        let row = adw::ActionRow::builder()
            .title(flag.title)
            .subtitle(flag.help)
            .build();
        row.set_tooltip_text(Some(flag.name));
        let current = config.borrow().flags.get(flag.name).cloned();
        let toggle = gtk::Switch::builder()
            .valign(gtk::Align::Center)
            .active(current.is_some())
            .build();
        let spin = (flag.kind == flags::Kind::Int).then(|| {
            let spin = gtk::SpinButton::with_range(0.0, 100000.0, 1.0);
            spin.set_valign(gtk::Align::Center);
            spin.set_value(
                current
                    .as_ref()
                    .and_then(Value::as_i64)
                    .or(flag.fast)
                    .unwrap_or(0) as f64,
            );
            spin.set_sensitive(current.is_some());
            row.add_suffix(&spin);
            spin
        });
        row.add_suffix(&toggle);
        let value_of = {
            let spin = spin.clone();
            move || match &spin {
                Some(spin) => Value::from(spin.value() as i64),
                None => Value::from(true),
            }
        };
        let store = {
            let config = config.clone();
            let name = flag.name.to_string();
            let value_of = value_of.clone();
            move |on: bool| {
                let mut c = config.borrow_mut();
                match on {
                    true => c.flags.insert(name.clone(), value_of()),
                    false => c.flags.remove(&name),
                };
                drop(c);
                save(&config);
            }
        };
        {
            let store = store.clone();
            let spin = spin.clone();
            toggle.connect_active_notify(move |t| {
                if let Some(spin) = &spin {
                    spin.set_sensitive(t.is_active());
                }
                store(t.is_active());
            });
        }
        if let Some(spin) = &spin {
            let toggle = toggle.clone();
            spin.connect_value_changed(move |_| {
                if toggle.is_active() {
                    store(true);
                }
            });
        }
        switches.push((flag, toggle, spin));
        group.add(&row);
    }
    let toasts = toasts.clone();
    preset.connect_clicked(move |_| {
        for (flag, toggle, spin) in &switches {
            if let Some(fast) = flag.fast {
                if let Some(spin) = spin {
                    spin.set_value(fast as f64);
                }
                toggle.set_active(true);
            }
        }
        toasts.add_toast(adw::Toast::new("Anti-aliasing and grass turned off"));
    });
    group
}

fn profiles_page(config: &Shared, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    let add_group = adw::PreferencesGroup::builder()
        .title("Per-game profiles")
        .description("Applied when a link names the game. Joining through a friend has no game in the link, so it uses the defaults.")
        .build();
    let entry = adw::EntryRow::builder()
        .title("Game link or place ID")
        .show_apply_button(true)
        .build();
    add_group.add(&entry);
    page.add(&add_group);
    let list = adw::PreferencesGroup::new();
    page.add(&list);
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();
    let refresh: Rc<dyn Fn()> = {
        let config = config.clone();
        let list = list.clone();
        let rows = rows.clone();
        Rc::new(move || {
            for row in rows.borrow_mut().drain(..) {
                list.remove(&row);
            }
            let profiles = config.borrow().profiles.clone();
            for profile in profiles {
                let row = profile_row(&config, &profile);
                list.add(&row);
                rows.borrow_mut().push(row.upcast());
            }
        })
    };
    refresh();
    let config = config.clone();
    let toasts = toasts.clone();
    entry.connect_apply(move |entry| {
        let text = entry.text().to_string();
        let Some(place_id) = text
            .split(|c: char| !c.is_ascii_digit())
            .find(|part| part.len() >= 3)
            .and_then(|part| part.parse::<u64>().ok())
        else {
            toasts.add_toast(adw::Toast::new("No place ID in that"));
            return;
        };
        if config.borrow().profile(place_id).is_some() {
            toasts.add_toast(adw::Toast::new("That game already has a profile"));
            return;
        }
        entry.set_text("");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(game_name(place_id));
        });
        let (config, refresh) = (config.clone(), refresh.clone());
        glib::timeout_add_local(Duration::from_millis(100), move || match rx.try_recv() {
            Ok(name) => {
                config.borrow_mut().profiles.push(Profile {
                    place_id,
                    name: name.unwrap_or_else(|| format!("Place {place_id}")),
                    ..Profile::default()
                });
                save(&config);
                refresh();
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(_) => glib::ControlFlow::Break,
        });
    });
    page.upcast()
}

/// The asset overlay: a switch, the folder, and what the last check found.
fn mods_page(config: &Shared, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::builder()
        .title("Asset overlay")
        .description("Replace Roblox's skybox, cursors, interface images, fonts and three interface sounds with your own. Put the files in the folder with the same paths as in Roblox's Contents/Resources. Ginrose checks every file before each launch and leaves out what it does not fully understand. Meshes, shaders, scripts, settings, effect and terrain textures and game sounds are never replaced. Changes that give you an advantage can get your account banned by Roblox.")
        .build();
    let enabled = {
        let on = config.borrow().overlay_enabled;
        let config = config.clone();
        switch_row(
            "Use the asset overlay",
            "Off: Roblox runs exactly as it was signed",
            on,
            move |on| {
                config.borrow_mut().overlay_enabled = on;
                save(&config);
            },
        )
    };
    group.add(&enabled);
    let folder = adw::ActionRow::builder()
        .title("Folder")
        .subtitle(paths::asset_overlay().display().to_string())
        .subtitle_selectable(true)
        .build();
    let open = gtk::Button::with_label("Open");
    open.set_valign(gtk::Align::Center);
    folder.add_suffix(&open);
    group.add(&folder);
    let check = gtk::Button::with_label("Check now");
    check.set_valign(gtk::Align::Center);
    let check_row = adw::ActionRow::builder()
        .title("Check the files")
        .subtitle("Also done on each launch")
        .build();
    check_row.add_suffix(&check);
    group.add(&check_row);
    page.add(&group);

    let list = adw::PreferencesGroup::builder().title("Files").build();
    page.add(&list);
    let rows: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::default();
    let show: Rc<dyn Fn(&overlay::Manifest)> = {
        let (list, rows) = (list.clone(), rows.clone());
        Rc::new(move |manifest| {
            for row in rows.borrow_mut().drain(..) {
                list.remove(&row);
            }
            let accepted = manifest
                .accepted
                .keys()
                .map(|p| (p, "Accepted".to_string()));
            let refused = manifest
                .refused
                .iter()
                .map(|(p, r)| (p, format!("Refused: {r}")));
            for (path, state) in accepted.chain(refused) {
                let row = adw::ActionRow::builder()
                    .title(path)
                    .subtitle(&state)
                    .use_markup(false)
                    .subtitle_selectable(true)
                    .build();
                list.add(&row);
                rows.borrow_mut().push(row);
            }
            if rows.borrow().is_empty() {
                let row = adw::ActionRow::builder()
                    .title("No files checked yet")
                    .build();
                list.add(&row);
                rows.borrow_mut().push(row);
            }
        })
    };
    show(&overlay::Manifest::load());

    let toasts_open = toasts.clone();
    open.connect_clicked(move |button| {
        let folder = paths::asset_overlay();
        if let Err(e) = std::fs::create_dir_all(&folder) {
            toasts_open.add_toast(adw::Toast::new(&e.to_string()));
            return;
        }
        let window = button.root().and_downcast::<gtk::Window>();
        let toasts = toasts_open.clone();
        gtk::FileLauncher::new(Some(&gio::File::for_path(&folder))).launch(
            window.as_ref(),
            None::<&gio::Cancellable>,
            move |result| {
                if result.is_err() {
                    toasts.add_toast(adw::Toast::new(&format!("Folder: {}", folder.display())));
                }
            },
        );
    });
    let toasts = toasts.clone();
    check.connect_clicked(move |button| {
        button.set_sensitive(false);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = roblox::installed()
                .ok_or_else(|| "Roblox is not installed yet".to_string())
                .and_then(|build| {
                    integrity::client(&build.app()).map_err(|e| integrity::explain(&e))?;
                    overlay::scan(&build.app(), &build.upload)
                });
            let _ = tx.send(result);
        });
        let (button, show, toasts) = (button.clone(), show.clone(), toasts.clone());
        glib::timeout_add_local(Duration::from_millis(100), move || match rx.try_recv() {
            Ok(result) => {
                button.set_sensitive(true);
                match result {
                    Ok(manifest) => {
                        let refused = manifest.refused.len();
                        toasts.add_toast(adw::Toast::new(&format!(
                            "{} accepted, {refused} refused",
                            manifest.accepted.len()
                        )));
                        show(&manifest);
                    }
                    Err(e) => toasts.add_toast(adw::Toast::new(&e)),
                }
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(_) => {
                button.set_sensitive(true);
                glib::ControlFlow::Break
            }
        });
    });
    page.upcast()
}

fn game_name(place_id: u64) -> Option<String> {
    let agent = roblox::agent();
    let universe: Value = agent
        .get(format!(
            "https://apis.roblox.com/universes/v1/places/{place_id}/universe"
        ))
        .call()
        .ok()?
        .body_mut()
        .read_json()
        .ok()?;
    let universe = universe["universeId"].as_u64()?;
    let games: Value = agent
        .get(format!(
            "https://games.roblox.com/v1/games?universeIds={universe}"
        ))
        .call()
        .ok()?
        .body_mut()
        .read_json()
        .ok()?;
    games["data"][0]["name"].as_str().map(String::from)
}

const FLAG_PRESETS: &[&str] = &["Default flags", "Fast preset", "No flags"];

fn profile_row(config: &Shared, profile: &Profile) -> adw::ExpanderRow {
    let row = adw::ExpanderRow::builder()
        .title(glib::markup_escape_text(&profile.name).as_str())
        .subtitle(format!("Place {}", profile.place_id))
        .build();
    let id = profile.place_id;
    let edit = {
        let config = config.clone();
        move |change: &dyn Fn(&mut Profile)| {
            if let Some(p) = config
                .borrow_mut()
                .profiles
                .iter_mut()
                .find(|p| p.place_id == id)
            {
                change(p);
            }
            save(&config);
        }
    };
    let e = edit.clone();
    row.add_row(&combo_row(
        "Graphics quality",
        "",
        &["Default", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"],
        u32::from(profile.quality),
        move |i| e(&|p| p.quality = i as u8),
    ));
    let cap = adw::SpinRow::with_range(0.0, 9999.0, 1.0);
    cap.set_title("Frame cap");
    cap.set_subtitle("0 keeps the default");
    cap.set_value(f64::from(profile.frame_cap));
    let e = edit.clone();
    cap.connect_value_notify(move |row| {
        let value = row.value() as u32;
        e(&|p| p.frame_cap = value)
    });
    row.add_row(&cap);
    let current = match profile.flags.is_empty() {
        true => 0,
        false if profile.flags.values().all(Value::is_null) => 2,
        false => 1,
    };
    let e = edit.clone();
    row.add_row(&combo_row(
        "FastFlags",
        "Fast preset turns off anti-aliasing and grass for this game",
        FLAG_PRESETS,
        current,
        move |i| {
            e(&|p| {
                p.flags.clear();
                for flag in flags::ALLOWLIST {
                    match (i, flag.fast) {
                        (1, Some(fast)) => {
                            p.flags.insert(flag.name.into(), Value::from(fast));
                        }
                        (2, _) => {
                            p.flags.insert(flag.name.into(), Value::Null);
                        }
                        _ => {}
                    }
                }
            })
        },
    ));
    let remove = gtk::Button::from_icon_name("user-trash-symbolic");
    remove.set_valign(gtk::Align::Center);
    remove.add_css_class("flat");
    remove.set_tooltip_text(Some("Remove this profile"));
    {
        let config = config.clone();
        let row = row.clone();
        remove.connect_clicked(move |_| {
            config.borrow_mut().profiles.retain(|p| p.place_id != id);
            save(&config);
            row.set_visible(false);
        });
    }
    row.add_suffix(&remove);
    row
}
