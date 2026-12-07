//! The Settings tab.

use adw::prelude::*;

use super::{PRESENTATIONS, QUALITIES, Shared, butter_row, combo_row, save, switch_row};
use crate::desktop;

pub fn page(config: &Shared, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    let c = config.borrow().clone();

    let performance = adw::PreferencesGroup::builder()
        .title("Performance")
        .build();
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
    performance.add(&cap);
    let shared = config.clone();
    performance.add(&combo_row(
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
    let current = PRESENTATIONS
        .iter()
        .position(|p| *p == c.presentation)
        .unwrap_or(0) as u32;
    performance.add(&combo_row(
        "Presentation",
        "mailbox: no tearing; immediate: lowest latency",
        PRESENTATIONS,
        current,
        move |i| {
            shared.borrow_mut().presentation = PRESENTATIONS[i as usize].to_string();
            save(&shared);
        },
    ));
    let shared = config.clone();
    performance.add(&switch_row(
        "VSync",
        "Caps frames to the monitor",
        c.vsync,
        move |on| {
            shared.borrow_mut().vsync = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    performance.add(&switch_row(
        "GameMode",
        "Run through gamemoderun",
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
    page.add(&performance);

    page.add(&super::game::flags_group(config, toasts));

    let discord = adw::PreferencesGroup::builder()
        .title("Discord")
        .description("Shows the game you are in on your Discord profile")
        .build();
    let shared = config.clone();
    discord.add(&switch_row(
        "Show on Discord",
        "",
        c.discord.enabled,
        move |on| {
            shared.borrow_mut().discord.enabled = on;
            save(&shared);
        },
    ));
    let id = adw::EntryRow::builder()
        .title("Own application ID (optional)")
        .text(&c.discord.app_id)
        .show_apply_button(true)
        .build();
    {
        let config = config.clone();
        let toasts = toasts.clone();
        id.connect_apply(move |row| {
            config.borrow_mut().discord.app_id = row.text().trim().to_string();
            save(&config);
            toasts.add_toast(adw::Toast::new("Saved; it takes effect on the next launch"));
        });
    }
    discord.add(&id);
    let shared = config.clone();
    discord.add(&switch_row(
        "Show the game",
        "Name, creator and icon; off shows only Roblox",
        c.discord.show_game,
        move |on| {
            shared.borrow_mut().discord.show_game = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    discord.add(&switch_row(
        "Game page button",
        "",
        c.discord.buttons,
        move |on| {
            shared.borrow_mut().discord.buttons = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    discord.add(&switch_row(
        "Show the operating system",
        "Over Ginrose's mark, such as \"Ginrose on Fedora Linux\"",
        c.discord.show_os,
        move |on| {
            shared.borrow_mut().discord.show_os = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    discord.add(&switch_row(
        "Let games set their status",
        "BloxstrapRPC messages from the game",
        c.discord.game_status,
        move |on| {
            shared.borrow_mut().discord.game_status = on;
            save(&shared);
        },
    ));
    page.add(&discord);

    let region = adw::PreferencesGroup::builder()
        .title("Server region")
        .description("Where the server you join is, for a few seconds over the game. Asks ipinfo.io about the server's address; works with Ginrose's own Rosemary")
        .build();
    let shared = config.clone();
    region.add(&switch_row(
        "Show the server's region",
        "",
        c.region_badge,
        move |on| {
            shared.borrow_mut().region_badge = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    region.add(&combo_row(
        "Position",
        "",
        &crate::region::POSITIONS.map(|(_, label)| label),
        crate::region::position_index(&c.region_position),
        move |index| {
            shared.borrow_mut().region_position = crate::region::position_name(index).to_string();
            save(&shared);
        },
    ));
    page.add(&region);

    let machine = adw::PreferencesGroup::builder()
        .title("This machine")
        .build();
    let shared = config.clone();
    machine.add(&switch_row(
        "NVIDIA only",
        "Keep Vulkan on the NVIDIA driver when it is installed",
        c.nvidia_only,
        move |on| {
            shared.borrow_mut().nvidia_only = on;
            save(&shared);
        },
    ));
    if !crate::paths::in_flatpak() {
        let shared = config.clone();
        machine.add(&switch_row(
            "Pause video wallpaper",
            "Through mpvpaper's pause list",
            c.pause_wallpaper,
            move |on| {
                shared.borrow_mut().pause_wallpaper = on;
                save(&shared);
            },
        ));
    }
    let shared = config.clone();
    machine.add(&switch_row(
        "Control for copy and paste",
        "Ctrl+A/C/V/X/Z act as Command, as the Mac client expects",
        c.control_edit_keys,
        move |on| {
            shared.borrow_mut().control_edit_keys = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    machine.add(&switch_row(
        "Update Roblox automatically",
        "Check before every launch",
        c.auto_update,
        move |on| {
            shared.borrow_mut().auto_update = on;
            save(&shared);
        },
    ));
    page.add(&machine);

    let rosemary = adw::PreferencesGroup::builder().title("Rosemary").build();
    let path = adw::EntryRow::builder()
        .title("Rosemary binary (blank: Ginrose's own, then PATH)")
        .text(&c.rosemary)
        .show_apply_button(true)
        .build();
    let apply_path = {
        let config = config.clone();
        let toasts = toasts.clone();
        move |text: String| {
            config.borrow_mut().rosemary = text;
            save(&config);
            let found = config.borrow().rosemary_path();
            toasts.add_toast(adw::Toast::new(&match found {
                Some(p) => format!("Using {}", p.display()),
                None => "That file does not exist".to_string(),
            }));
        }
    };
    {
        let apply_path = apply_path.clone();
        path.connect_apply(move |row| apply_path(row.text().trim().to_string()));
    }
    if !crate::paths::in_flatpak() {
        rosemary.add(&path);
        let path = path.clone();
        if let Some(row) = butter_row(&c.rosemary, move |text| {
            path.set_text(&text);
            apply_path(text);
        }) {
            rosemary.add(&row);
        }
    }
    let links = adw::ActionRow::builder()
        .title("Open Roblox links with Ginrose")
        .subtitle(if desktop::is_default() {
            "Ginrose opens them now"
        } else {
            "Another program opens them now"
        })
        .build();
    let take = gtk::Button::with_label("Use Ginrose");
    take.set_valign(gtk::Align::Center);
    {
        let toasts = toasts.clone();
        let links = links.clone();
        take.connect_clicked(move |_| match desktop::install(true) {
            Ok(()) => {
                links.set_subtitle("Ginrose opens them now");
                toasts.add_toast(adw::Toast::new("Roblox links now open with Ginrose"));
            }
            Err(e) => toasts.add_toast(adw::Toast::new(&e)),
        });
    }
    if crate::paths::in_flatpak() {
        links.set_subtitle(&format!(
            "Run on the host: {}",
            desktop::host_default_command()
        ));
        links.set_subtitle_selectable(true);
    } else {
        links.add_suffix(&take);
    }
    rosemary.add(&links);
    page.add(&rosemary);
    page.upcast()
}
